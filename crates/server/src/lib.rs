pub mod config;
mod intake;
pub mod state;
mod tools;
mod voice;

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{
        ConnectInfo, DefaultBodyLimit, Multipart, Path, State, WebSocketUpgrade,
        multipart::MultipartError,
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use formschema::Status;
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
};
use uuid::Uuid;

use state::{App, Session, lock};

const CONTENT_POLICY: &str = "default-src 'self'; connect-src 'self' blob: ws: wss:; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; \
     worker-src 'self' blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

pub struct Failure(StatusCode, String);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

fn fail<T>(status: StatusCode, message: impl Into<String>) -> Result<T, Failure> {
    Err(Failure(status, message.into()))
}

type Shared = State<Arc<App>>;

pub fn app(state: Arc<App>) -> Router {
    let web = ServeDir::new(&state.config.web_dir)
        .fallback(ServeFile::new(state.config.web_dir.join("index.html")));
    let samples = ServeDir::new(&state.config.samples_dir);
    let fixed =
        |name, value| SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value));
    // Room for the multipart wrapper around the largest allowed file.
    let upload_limit = DefaultBodyLimit::max(state.config.max_bytes + 64 * 1024);
    let missing = || async { Failure(StatusCode::NOT_FOUND, "Not found.".into()) };
    let api = Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/config", get(settings))
        .route("/api/forms", post(upload).layer(upload_limit))
        .route("/api/forms/{id}", get(show).delete(forget))
        .route("/api/forms/{id}/fields/{field}", patch(edit))
        .route("/api/forms/{id}/original", get(original))
        .route("/api/forms/{id}/filled", get(filled))
        .route("/api/forms/{id}/voice", get(call))
        .route("/api", get(missing))
        .route("/api/{*rest}", get(missing))
        .layer(fixed(header::CACHE_CONTROL, "no-store"));
    // A missing script must not come back as the home page.
    let assets = ServeDir::new(state.config.web_dir.join("assets"));
    api.nest_service("/samples", samples)
        .nest_service("/assets", assets)
        .fallback_service(web)
        // Without this, browsers may show an old page whose scripts are gone.
        .layer(fixed(header::CACHE_CONTROL, "no-cache"))
        .layer(fixed(header::CONTENT_SECURITY_POLICY, CONTENT_POLICY))
        .layer(fixed(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        // Browsers ignore this over plain HTTP, so running locally is unaffected.
        .layer(fixed(header::STRICT_TRANSPORT_SECURITY, "max-age=31536000"))
        .layer(fixed(header::REFERRER_POLICY, "no-referrer"))
        .with_state(state)
}

async fn settings(State(app): Shared) -> Json<Value> {
    Json(json!({
        "practice": app.practice,
        "documents": app.config.di.is_some(),
        "keeps_calls": app.config.resume_calls,
        "access_code": app.config.access_code.is_some(),
        "max_mb": app.config.max_bytes / 1024 / 1024,
        "max_pages": app.config.max_pages,
    }))
}

fn view(session: &Session) -> Json<Value> {
    let progress = lock(&session.progress);
    Json(json!({ "form": progress.form, "reading": progress.reading, "notices": progress.notices }))
}

fn find(app: &App, id: Uuid) -> Result<Arc<Session>, Failure> {
    app.session(id).ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            "This form has expired. Please upload it again.".into(),
        )
    })
}

fn caller(app: &App, headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    // The last entry is the one our own proxy added, even if the caller sent the header too.
    let last = headers.get_all("x-forwarded-for").iter().next_back();
    let last = last
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .and_then(|v| {
            let v = v.trim();
            v.parse()
                .ok()
                .or_else(|| v.parse::<SocketAddr>().ok().map(|a| a.ip()))
        });
    last.filter(|_| app.config.trust_proxy).unwrap_or(peer.ip())
}

async fn upload(
    State(app): Shared,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    mut body: Multipart,
) -> Result<(StatusCode, Json<Value>), Failure> {
    let from = caller(&app, &headers, peer);
    let code = headers.get("x-access-code").and_then(|v| v.to_str().ok());
    if let Err(reason) = app.check_code(from, code.unwrap_or_default()) {
        return fail(StatusCode::FORBIDDEN, reason);
    }
    if !app.allow_upload(from) {
        return fail(
            StatusCode::TOO_MANY_REQUESTS,
            "You've uploaded a lot of forms. Please try again in ten minutes.",
        );
    }
    let too_big = || {
        Failure(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!(
                "That file is over {} MB.",
                app.config.max_bytes / 1024 / 1024
            ),
        )
    };
    let unreadable = |e: MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return too_big();
        }
        let message = "That upload didn't arrive properly. Please try again.";
        Failure(StatusCode::BAD_REQUEST, message.into())
    };
    let mut pdf = None;
    while let Some(part) = body.next_field().await.map_err(unreadable)? {
        if part.name() == Some("file") {
            pdf = Some(part.bytes().await.map_err(unreadable)?.to_vec());
        }
    }
    let Some(pdf) = pdf else {
        return fail(StatusCode::BAD_REQUEST, "Please choose a PDF file.");
    };
    if pdf.len() > app.config.max_bytes {
        return Err(too_big());
    }
    // Parsing is CPU work, so keep it off the async threads.
    let runtime = tokio::runtime::Handle::current();
    let shared = app.clone();
    let opened = tokio::task::spawn_blocking(move || {
        let _guard = runtime.enter();
        intake::begin(&shared, pdf)
    });
    match opened.await {
        Ok(Ok(session)) => Ok((StatusCode::CREATED, view(&session))),
        Ok(Err(error)) => fail(StatusCode::UNPROCESSABLE_ENTITY, error.to_string()),
        Err(_) => fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "That file isn't a PDF I can read.",
        ),
    }
}

async fn show(State(app): Shared, Path(id): Path<Uuid>) -> Result<Json<Value>, Failure> {
    Ok(view(&*find(&app, id)?))
}

async fn forget(State(app): Shared, Path(id): Path<Uuid>) -> StatusCode {
    app.remove(id);
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct Edit {
    /// Empty clears the answer.
    value: String,
}

async fn edit(
    State(app): Shared,
    Path((id, field)): Path<(Uuid, String)>,
    Json(edit): Json<Edit>,
) -> Result<Json<Value>, Failure> {
    let session = find(&app, id)?;
    let mut progress = lock(&session.progress);
    if progress.reading {
        return fail(
            StatusCode::CONFLICT,
            "I'm still reading the form. Please try again in a moment.",
        );
    }
    let Some(target) = progress.form.fields.iter_mut().find(|f| f.id == field) else {
        return fail(StatusCode::NOT_FOUND, "There is no such question.");
    };
    if edit.value.trim().is_empty() {
        target.value = None;
        target.status = if target.required {
            Status::Empty
        } else {
            Status::Skipped
        };
    } else {
        match tools::check(target, &edit.value) {
            Ok(value) => {
                target.value = Some(value);
                target.status = Status::Confirmed;
            }
            Err(reason) => return fail(StatusCode::UNPROCESSABLE_ENTITY, reason),
        }
    }
    let saved = target.clone();
    progress.attempts.remove(&field);
    Ok(Json(json!({ "field": saved })))
}

fn pdf(bytes: Vec<u8>, name: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/pdf"),
        (header::CONTENT_DISPOSITION, name),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, bytes).into_response()
}

async fn original(State(app): Shared, Path(id): Path<Uuid>) -> Result<Response, Failure> {
    Ok(pdf(
        find(&app, id)?.original.clone(),
        "inline; filename=\"original.pdf\"",
    ))
}

async fn filled(State(app): Shared, Path(id): Path<Uuid>) -> Result<Response, Failure> {
    let session = find(&app, id)?;
    let form = lock(&session.progress).form.clone();
    if !intake::complete(&form) {
        return fail(
            StatusCode::CONFLICT,
            "Some required questions still need answers.",
        );
    }
    let result = tokio::task::spawn_blocking(move || pdffill::fill(&session.original, &form)).await;
    let Ok(Ok(filled)) = result else {
        tracing::error!(session = %id, "could not fill the form");
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "I couldn't write your answers into this PDF.",
        );
    };
    let mut response = pdf(filled.pdf, "inline; filename=\"filled-form.pdf\"");
    if let Ok(ids) = HeaderValue::from_str(&filled.unsupported.join(",")) {
        response.headers_mut().insert("x-unsupported-fields", ids);
    }
    Ok(response)
}

async fn call(
    State(app): Shared,
    Path(id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> Result<Response, Failure> {
    let session = find(&app, id)?;
    Ok(ws
        .max_message_size(256 * 1024)
        .on_upgrade(move |socket| voice::handle(socket, app, session)))
}
