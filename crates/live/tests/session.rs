use live::{
    Error, Event, Input, Session, SessionConfig, ToolResult, VoiceAgent, gemini::Gemini, mock,
};
use serde_json::json;

fn gemini(base: String) -> Gemini {
    Gemini {
        base,
        model: "gemini-live-1".into(),
        voice: None,
        key: "secret-key".into(),
    }
}

async fn next(session: &mut Session) -> Event {
    tokio::time::timeout(std::time::Duration::from_secs(5), session.events.recv())
        .await
        .expect("timed out")
        .expect("ended")
}

#[tokio::test]
async fn a_turn_with_a_tool_call() {
    let mut session = gemini(mock::start().await.unwrap())
        .connect(SessionConfig::default())
        .await
        .ok()
        .unwrap();
    session
        .input
        .send(Input::Audio(vec![0; 320]))
        .await
        .unwrap();
    session
        .input
        .send(Input::Text("[start]".into()))
        .await
        .unwrap();
    let Event::ToolCalls(calls) = next(&mut session).await else {
        panic!("expected a tool call")
    };
    assert_eq!(calls[0].name, "get_form_status");
    let response = json!({ "next": { "id": "name", "question": "What is your name?" } });
    session
        .input
        .send(Input::ToolResults(vec![ToolResult {
            id: calls[0].id.clone(),
            name: calls[0].name.clone(),
            response,
        }]))
        .await
        .unwrap();
    assert!(matches!(next(&mut session).await, Event::Audio(pcm) if pcm.len() == 12000));
    assert!(
        matches!(next(&mut session).await, Event::AgentSaid(t) if t.ends_with("What is your name?"))
    );
    assert_eq!(next(&mut session).await, Event::TurnComplete);
    session
        .input
        .send(Input::Text(mock::DROP.into()))
        .await
        .unwrap();
    assert_eq!(next(&mut session).await, Event::Closed);
}

/// Google keeps a resumable call for up to 24 hours, so that is only asked for when wanted.
#[tokio::test]
async fn calls_are_resumable_only_when_asked() {
    let base = mock::start().await.unwrap();
    for resumable in [false, true] {
        let config = SessionConfig {
            resumable,
            ..SessionConfig::default()
        };
        let mut session = gemini(base.clone()).connect(config).await.ok().unwrap();
        session
            .input
            .send(Input::Text("[start]".into()))
            .await
            .unwrap();
        let first = next(&mut session).await;
        assert_eq!(first == Event::Resumable("mock-handle".into()), resumable);
    }
}

#[tokio::test]
async fn connection_errors_do_not_reveal_the_key() {
    let error = gemini("ws://127.0.0.1:1".into())
        .connect(SessionConfig::default())
        .await
        .err()
        .unwrap();
    assert!(matches!(error, Error::Connect));
    assert!(!format!("{error} {error:?}").contains("secret-key"));
}
