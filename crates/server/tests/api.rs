use std::{net::SocketAddr, time::Duration};

use formtalk::{app, config::Config, state::App};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode, multipart};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

const REGISTRATION: &[u8] = include_bytes!("../../../samples/patient-registration.pdf");
const SCAN: &[u8] = include_bytes!("../../../samples/insurance-claim-scanned.pdf");

/// Never uses real services, whatever is in the environment.
async fn start(change: impl FnOnce(&mut Config)) -> String {
    start_app(change).await.0
}

async fn start_app(change: impl FnOnce(&mut Config)) -> (String, std::sync::Arc<App>) {
    let mut config = Config::from_env();
    config.gemini_key = None;
    config.di = None;
    config.access_code = None;
    change(&mut config);
    let state = App::new(config).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let running = state.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app(state).into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    });
    (format!("127.0.0.1:{}", address.port()), running)
}

async fn post(host: &str, pdf: Vec<u8>) -> reqwest::Response {
    let form =
        multipart::Form::new().part("file", multipart::Part::bytes(pdf).file_name("form.pdf"));
    Client::new()
        .post(format!("http://{host}/api/forms"))
        .header("x-access-code", "wombat")
        .multipart(form)
        .send()
        .await
        .unwrap()
}

/// Uploads and waits until the form is ready. Returns its address and contents.
async fn upload(host: &str, pdf: &[u8]) -> (String, Value) {
    let created: Value = post(host, pdf.to_vec()).await.json().await.unwrap();
    let url = format!(
        "{host}/api/forms/{}",
        created["form"]["form_id"].as_str().unwrap()
    );
    for _ in 0..100 {
        let now: Value = reqwest::get(format!("http://{url}"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if now["reading"] == false {
            return (url, now);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the form was never ready");
}

struct Talk(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Talk {
    async fn start(url: &str) -> Self {
        let mut talk = Self(connect_async(format!("ws://{url}/voice")).await.unwrap().0);
        talk.send(json!({ "type": "start" })).await;
        talk
    }

    async fn send(&mut self, value: Value) {
        self.0.send(Message::text(value.to_string())).await.unwrap();
    }

    /// Collects messages up to and including one of type `last`.
    async fn until(&mut self, last: &str) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let message = tokio::time::timeout(Duration::from_secs(10), self.0.next())
                .await
                .unwrap_or_else(|_| panic!("no {last}: {seen:?}"));
            match message
                .unwrap_or_else(|| panic!("closed before {last}: {seen:?}"))
                .unwrap()
            {
                Message::Text(t) => {
                    let value: Value = serde_json::from_str(&t).unwrap();
                    let done = value["type"] == last;
                    seen.push(value);
                    if done {
                        return seen;
                    }
                }
                Message::Binary(pcm) => seen.push(json!({ "type": "audio", "bytes": pcm.len() })),
                _ => {}
            }
        }
    }

    async fn say(&mut self, text: &str) -> Vec<Value> {
        self.send(json!({ "type": "text", "text": text })).await;
        self.until("turn_complete").await
    }
}

fn reply(messages: &[Value]) -> &str {
    messages
        .iter()
        .rfind(|m| m["type"] == "caption")
        .and_then(|m| m["text"].as_str())
        .unwrap_or_default()
}

#[tokio::test]
async fn the_whole_interview() {
    let host = start(|_| {}).await;
    let (url, ready) = upload(&host, REGISTRATION).await;
    assert_eq!(ready["form"]["fields"].as_array().unwrap().len(), 18);

    let early = reqwest::get(format!("http://{url}/filled")).await.unwrap();
    assert_eq!(early.status(), StatusCode::CONFLICT);

    let mut talk = Talk::start(&url).await;
    let hello = talk.until("turn_complete").await;
    assert!(hello.iter().any(|m| m["type"] == "audio"));
    assert!(reply(&hello).contains("Full name"), "{}", reply(&hello));

    talk.say("Jane Citizen").await;
    let future = talk.say("3 March 2085").await;
    assert!(
        reply(&future).starts_with("That date is in the future."),
        "{}",
        reply(&future)
    );
    talk.say("third of March eighty-five").await;
    let help = talk.say("What's a Medicare IRN?").await;
    assert!(
        reply(&help).contains("page 2") && reply(&help).contains("single digit"),
        "{}",
        reply(&help)
    );

    // The service drops the connection part way. Answers must survive.
    let back = talk.say(live::mock::DROP).await;
    assert!(
        reply(&back).ends_with("What should I put for Sex?"),
        "{}",
        reply(&back)
    );
    talk.say("female").await;
    for answer in [
        "jane at example dot com",
        "0412 345 678",
        "1 Sample Street",
        "Sampleville",
        "New South Wales",
        "2000",
        "2123 45670 1",
        "one",
        "skip",
        "Sam Citizen",
        "skip",
        "oh four one two triple three double seven eight",
        "None",
        "skip",
    ] {
        let heard = talk.say(answer).await;
        assert!(
            !reply(&heard).contains("say it again"),
            "{answer}: {}",
            reply(&heard)
        );
    }
    let last = talk.say("yes please").await;
    assert!(last.iter().any(|m| m["type"] == "review"), "{last:?}");

    let filled = reqwest::get(format!("http://{url}/filled")).await.unwrap();
    assert_eq!(filled.status(), StatusCode::OK);
    let doc = lopdf::Document::load_mem(&filled.bytes().await.unwrap()).unwrap();
    let value = |name: &str| {
        let field = formschema::acroform::fields(&doc)
            .into_iter()
            .find(|f| f.name == name)
            .unwrap();
        let stored = doc.get_dictionary(field.id).unwrap().get(b"V").unwrap();
        lopdf::decode_text_string(stored)
            .unwrap_or_else(|_| String::from_utf8_lossy(stored.as_name().unwrap()).into_owned())
    };
    assert_eq!(value("personal.full_name"), "Jane Citizen");
    assert_eq!(value("personal.date_of_birth"), "03/03/1985");
    assert_eq!(value("personal.sex"), "Female");
    assert_eq!(value("personal.email"), "jane@example.com");
    assert_eq!(value("address.state"), "NSW");
    assert_eq!(value("emergency.contact_phone"), "0412 333 778");
    assert_eq!(value("health.interpreter"), "Yes");
}

#[tokio::test]
async fn answers_survive_leaving_and_coming_back() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    talk.say("Jane Citizen").await;
    let mut second = Talk::start(&url).await;
    assert!(
        second
            .until("ended")
            .await
            .iter()
            .any(|m| m["message"] == "This form is already in a call.")
    );
    talk.0.close(None).await.unwrap();
    drop(talk);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let mut again = Talk::start(&url).await;
    let hello = again.until("turn_complete").await;
    assert!(reply(&hello).contains("Date of birth"), "{}", reply(&hello));
}

#[tokio::test]
async fn three_failures_move_a_required_question_to_review() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    talk.say("Jane Citizen").await;
    for _ in 0..3 {
        talk.say("yesterday").await;
    }
    let status = talk.say("female").await;
    assert!(
        status.iter().any(|m| m["type"] == "field"
            && m["field"]["id"] == "sex"
            && m["field"]["value"] == "Female"),
        "{status:?}"
    );
}

#[tokio::test]
async fn typed_corrections_use_the_same_checks() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let edit = |field: &'static str, value: &'static str| {
        let request = Client::new()
            .patch(format!("http://{url}/fields/{field}"))
            .json(&json!({ "value": value }));
        async move { request.send().await.unwrap() }
    };
    assert_eq!(
        edit("medicare_number", "2123 45671 1").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let saved: Value = edit("medicare_number", "2123456701")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        (&saved["field"]["value"], &saved["field"]["status"]),
        (&json!("2123 45670 1"), &json!("confirmed"))
    );
    let cleared: Value = edit("medicare_number", "").await.json().await.unwrap();
    assert_eq!(cleared["field"]["status"], "empty");
    assert_eq!(edit("nope", "x").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn scanned_sample_and_forgetting() {
    let host = start(|_| {}).await;
    let (url, ready) = upload(&host, SCAN).await;
    assert_eq!(ready["form"]["fields"].as_array().unwrap().len(), 8);
    assert_eq!(ready["form"]["title"], "Insurance Claim");
    Client::new()
        .delete(format!("http://{url}"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        reqwest::get(format!("http://{url}/original"))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn limits() {
    let host = start(|c| {
        c.access_code = Some("wombat".into());
        c.uploads_per_ten_minutes = 4;
        c.max_voice_sessions = 0;
    })
    .await;
    assert_eq!(
        post(&host, b"hello".to_vec()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        post(&host, vec![b'x'; 10 * 1024 * 1024 + 1]).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let (url, _) = upload(&host, REGISTRATION).await;
    let refused = || {
        let url = url.clone();
        async move {
            Talk::start(&url).await.until("error").await.pop().unwrap()["message"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    assert!(refused().await.starts_with("FormTalk is busy"));
    post(&host, b"hello".to_vec()).await;
    assert_eq!(
        post(&host, REGISTRATION.to_vec()).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn the_access_code_guards_uploads_and_guessing_is_limited() {
    let host = start(|c| {
        c.access_code = Some("wombat".into());
        c.trust_proxy = true;
        c.uploads_per_ten_minutes = 1;
    })
    .await;
    let send = |code: &'static str, from: [&'static str; 2]| {
        let part = multipart::Part::bytes(REGISTRATION.to_vec()).file_name("form.pdf");
        let request = Client::new()
            .post(format!("http://{host}/api/forms"))
            .header("x-access-code", code)
            .header("x-forwarded-for", from[0])
            .header("x-forwarded-for", from[1]);
        async move {
            let form = multipart::Form::new().part("file", part);
            request.multipart(form).send().await.unwrap()
        }
    };
    // An empty box isn't a guess.
    for _ in 0..11 {
        let refused = send("", ["1.1.1.1", "2.2.2.2"]).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    }
    for _ in 0..10 {
        let refused = send("koala", ["1.1.1.1", "2.2.2.2"]).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    }
    let blocked: Value = send("wombat", ["1.1.1.1", "2.2.2.2"])
        .await
        .json()
        .await
        .unwrap();
    assert!(blocked["error"].as_str().unwrap().starts_with("Too many"));
    // The first header came from the caller, so changing it must not reset the limit.
    let sent = |first| send("wombat", [first, "3.3.3.3:5000"]);
    assert_eq!(sent("4.4.4.4").await.status(), StatusCode::CREATED);
    assert_eq!(
        sent("5.5.5.5").await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn deleting_a_form_ends_its_calls() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    let (waiting, _) = connect_async(format!("ws://{url}/voice")).await.unwrap();
    Client::new()
        .delete(format!("http://{url}"))
        .send()
        .await
        .unwrap();
    let last = talk.until("ended").await;
    assert!(last[0]["message"].as_str().unwrap().contains("deleted"));
    // A second connection, opened before the form went, can't carry on either.
    let mut waiting = Talk(waiting);
    waiting.send(json!({ "type": "start" })).await;
    let last = waiting.until("ended").await;
    assert!(last.iter().any(|m| m["type"] == "error"), "{last:?}");
}

#[tokio::test]
async fn an_expired_form_ends_its_call() {
    let (host, app) = start_app(|c| c.session_ttl = Duration::from_millis(1500)).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    tokio::time::sleep(Duration::from_millis(1600)).await;
    app.sweep();
    let last = talk.until("ended").await;
    assert!(last[0]["message"].as_str().unwrap().contains("deleted"));
}

#[tokio::test]
async fn the_page_is_told_which_question_is_being_asked() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    talk.say("Jane Citizen").await;
    let mut last = Vec::new();
    for _ in 0..3 {
        last = talk.say("banana").await;
    }
    let asking = last.iter().rfind(|m| m["type"] == "asking").unwrap();
    assert_eq!(asking["field"], "sex");
    assert!(reply(&last).starts_with("Let's leave that one."));
}

#[tokio::test]
async fn careless_and_hostile_requests() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let answers = reqwest::get(format!("http://{url}")).await.unwrap();
    assert_eq!(answers.headers()["cache-control"], "no-store");
    for missing in ["assets/old.js", "api", "api/nope"] {
        let response = reqwest::get(format!("http://{host}/{missing}"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{missing}");
    }
    let garbled = Client::new()
        .post(format!("http://{host}/api/forms"))
        .header("content-type", "multipart/form-data; boundary=zz")
        .body("garbage")
        .send()
        .await
        .unwrap();
    assert_eq!(garbled.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_privacy_page_is_told_whether_forms_go_to_the_layout_service() {
    for connected in [false, true] {
        let host = start(|c| {
            c.di = connected.then(|| ("http://127.0.0.1:9".into(), "key".into()));
        })
        .await;
        let settings: Value = reqwest::get(format!("http://{host}/api/config"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(settings["documents"], connected);
        assert_eq!(settings["practice"], true);
    }
}

/// An old copy of the page asks for scripts that a new release has removed.
#[tokio::test]
async fn browsers_check_for_a_new_page() {
    let host = start(|c| c.web_dir = "../../web".into()).await;
    let page = reqwest::get(format!("http://{host}/")).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let cache = page.headers().get("cache-control");
    assert_eq!(cache.unwrap(), "no-cache");
    // Answers must never travel unencrypted once a browser has seen the site over HTTPS.
    let https = page.headers().get("strict-transport-security");
    assert_eq!(https.unwrap(), "max-age=31536000");
}

/// Not everyone has an email address or a Medicare card.
#[tokio::test]
async fn required_questions_can_be_left_blank() {
    let host = start(|_| {}).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    let mut finished = false;
    for _ in 0..18 {
        let heard = talk.say("skip").await;
        assert!(!reply(&heard).contains("say it again"), "{}", reply(&heard));
        if heard.iter().any(|m| m["type"] == "review") {
            finished = true;
            break;
        }
    }
    assert!(finished, "the interview never reached the review screen");
    let form: Value = reqwest::get(format!("http://{url}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let email = &form["form"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "email")
        .unwrap();
    assert_eq!(email["status"], "skipped");
    let filled = reqwest::get(format!("http://{url}/filled")).await.unwrap();
    assert_eq!(filled.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_quiet_agent_is_prompted_to_ask_the_next_question() {
    let host = start(|c| c.nudge_after = Duration::from_millis(300)).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    talk.say("Jane Citizen").await;
    // The agent ends its turn without a question, then the app prompts it once.
    let quiet = talk.say(live::mock::QUIET).await;
    assert!(!reply(&quiet).contains('?'), "{}", reply(&quiet));
    let prompted = talk.until("turn_complete").await;
    assert!(
        reply(&prompted).contains("Date of birth"),
        "{}",
        reply(&prompted)
    );
}

#[tokio::test]
async fn the_user_speaking_first_means_no_prompt() {
    let host = start(|c| c.nudge_after = Duration::from_millis(300)).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    talk.say(live::mock::QUIET).await;
    let answer = talk.say("Jane Citizen").await;
    assert!(
        reply(&answer).contains("Date of birth"),
        "{}",
        reply(&answer)
    );
    // Nothing else should arrive: the user spoke before the prompt was due.
    let extra = tokio::time::timeout(Duration::from_millis(800), talk.0.next()).await;
    assert!(extra.is_err(), "{extra:?}");
}

#[tokio::test]
async fn using_a_form_keeps_it_until_the_hard_limit() {
    let (host, app) = start_app(|c| {
        c.session_ttl = Duration::from_millis(1000);
        c.session_max = Duration::from_millis(2600);
    })
    .await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let look = || async {
        reqwest::get(format!("http://{url}"))
            .await
            .unwrap()
            .status()
    };
    // Looked at every 700 ms, so it is never idle for a whole second.
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(700)).await;
        app.sweep();
        assert_eq!(look().await, StatusCode::OK);
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    app.sweep();
    assert_eq!(look().await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unused_form_expires() {
    let (host, app) = start_app(|c| c.session_ttl = Duration::from_millis(500)).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    app.sweep();
    let status = reqwest::get(format!("http://{url}"))
        .await
        .unwrap()
        .status();
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_silent_user_is_checked_on_once() {
    let host = start(|c| c.check_in_after = Duration::from_millis(300)).await;
    let (url, _) = upload(&host, REGISTRATION).await;
    let mut talk = Talk::start(&url).await;
    talk.until("turn_complete").await;
    // The user doesn't answer the first question, so the agent checks on them.
    let check = talk.until("turn_complete").await;
    assert!(reply(&check).contains("still there"), "{}", reply(&check));
    assert!(reply(&check).contains("Full name"), "{}", reply(&check));
    // Only once, until the user speaks again.
    let extra = tokio::time::timeout(Duration::from_millis(900), talk.0.next()).await;
    assert!(extra.is_err(), "{extra:?}");
}
