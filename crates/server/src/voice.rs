//! Joins a browser to a voice session and runs the tools in between.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use axum::extract::ws::{Message, WebSocket};
use live::{Event, Input, Session as Call, SessionConfig, ToolResult};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    state::{App, Session, lock},
    tools,
};

const MAX_RECONNECTS: u32 = 5;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum FromBrowser {
    Start,
    Text { text: String },
    MicOff,
}

/// Marks the session as in a call until dropped.
struct InCall(Arc<Session>);

impl Drop for InCall {
    fn drop(&mut self) {
        self.0.in_call.store(false, Ordering::Release);
    }
}

pub async fn handle(mut socket: WebSocket, app: Arc<App>, session: Arc<Session>) {
    let reason = match talk(&mut socket, &app, &session).await {
        Ok(reason) => reason,
        Err(message) => {
            let _ = send(&mut socket, json!({ "type": "error", "message": message })).await;
            "error"
        }
    };
    tracing::info!(session = %session.id, reason, "call ended");
    let _ = send(&mut socket, json!({ "type": "ended", "reason": reason })).await;
    let _ = socket.send(Message::Close(None)).await;
}

async fn send(socket: &mut WebSocket, value: Value) -> Result<(), ()> {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .map_err(drop)
}

async fn started(socket: &mut WebSocket) -> Option<()> {
    let first = tokio::time::timeout(Duration::from_secs(10), socket.recv())
        .await
        .ok()??
        .ok()?;
    match serde_json::from_str(first.to_text().ok()?).ok()? {
        FromBrowser::Start => Some(()),
        _ => None,
    }
}

async fn talk(
    socket: &mut WebSocket,
    app: &App,
    session: &Arc<Session>,
) -> Result<&'static str, &'static str> {
    // No access code here: a form only exists once its owner has given the code.
    started(socket)
        .await
        .ok_or("The call didn't start properly. Please try again.")?;
    let (reading, empty) = {
        let progress = lock(&session.progress);
        (progress.reading, progress.form.fields.is_empty())
    };
    if reading {
        return Err("I'm still reading the form. Please try again in a moment.");
    }
    if empty {
        return Err("There are no questions on this form for me to ask.");
    }
    if session.in_call.swap(true, Ordering::AcqRel) {
        return Err("This form is already in a call.");
    }
    let _in_call = InCall(session.clone());
    let _slot = app
        .voice_slots
        .try_acquire()
        .map_err(|_| "FormTalk is busy right now. Please try again in a few minutes.")?;

    let mut call = connect(app, session, None).await?;
    let resuming = lock(&session.progress)
        .form
        .fields
        .iter()
        .any(|f| f.value.is_some());
    let opening = if resuming {
        "[The user is back. Some answers are already saved. Check get_form_status, say welcome back and carry on.]"
    } else {
        "[The user has joined. Start the interview.]"
    };
    let _ = call.input.send(Input::Text(opening.into())).await;
    if send(socket, json!({ "type": "ready" })).await.is_err() {
        return Ok("browser left");
    }

    let mut deleted = session.deleted.subscribe();
    let deadline = tokio::time::sleep(app.config.max_voice_time);
    tokio::pin!(deadline);
    let mut handle: Option<String> = None;
    let mut reconnects = 0;
    // Models sometimes stop without asking anything. If the user stays quiet too, prompt once.
    let mut turn = String::new();
    let mut nudge = Nudge::default();
    loop {
        let event = tokio::select! {
            () = &mut deadline => return Ok("time limit"),
            () = nudge.due() => {
                if let Some(text) = waiting(session, nudge.asked) {
                    tracing::info!(session = %session.id, "prompting a quiet agent");
                    let _ = call.input.send(Input::Text(text)).await;
                }
                nudge.fired();
                continue;
            }
            () = async { drop(deleted.wait_for(|gone| *gone).await) } => {
                return Err("This form has been deleted. Please upload it again.");
            }
            message = socket.recv() => {
                let input = match message {
                    Some(Ok(Message::Binary(pcm))) => Input::Audio(pcm.to_vec()),
                    Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                        Ok(FromBrowser::Text { text }) => match typed(&text) {
                            Some(text) => {
                                nudge.reset();
                                Input::Text(text)
                            }
                            None => continue,
                        },
                        Ok(FromBrowser::MicOff) => Input::AudioEnd,
                        _ => continue,
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok("browser left"),
                    Some(Ok(_)) => continue,
                };
                // If this fails, the closed event below reconnects.
                let _ = call.input.send(input).await;
                continue;
            }
            event = call.events.recv() => event.unwrap_or(Event::Closed),
        };
        // Talking counts as using the form.
        session.touch();
        let sent = match event {
            Event::Audio(pcm) => socket.send(Message::Binary(pcm.into())).await.map_err(drop),
            Event::UserSaid(text) => {
                nudge.reset();
                send(
                    socket,
                    json!({ "type": "caption", "who": "user", "text": text }),
                )
                .await
            }
            Event::AgentSaid(text) => {
                nudge.cancel();
                turn.push_str(&text);
                send(
                    socket,
                    json!({ "type": "caption", "who": "agent", "text": text }),
                )
                .await
            }
            Event::Interrupted => {
                nudge.reset();
                send(socket, json!({ "type": "interrupted" })).await
            }
            Event::TurnComplete => {
                reconnects = 0;
                // Only a turn that spoke counts. A turn of tool calls alone says nothing either way.
                if !turn.trim().is_empty() {
                    let asked = turn.contains('?');
                    let after = if asked {
                        app.config.check_in_after
                    } else {
                        app.config.nudge_after
                    };
                    nudge.arm(after, asked);
                }
                turn.clear();
                send(socket, json!({ "type": "turn_complete" })).await
            }
            Event::Resumable(new) => {
                handle = Some(new);
                Ok(())
            }
            // Answers already saved stay saved. The user can correct them.
            Event::ToolsCancelled(_) => Ok(()),
            Event::ToolCalls(calls) => {
                let mut results = Vec::new();
                let mut sent = Ok(());
                for c in calls {
                    let (response, updates) = execute(app, session, &c.name, &c.args).await;
                    for update in updates {
                        sent = sent.and(send(socket, update).await);
                    }
                    results.push(ToolResult {
                        id: c.id,
                        name: c.name,
                        response,
                    });
                }
                let _ = call.input.send(Input::ToolResults(results)).await;
                sent
            }
            Event::GoingAway | Event::Closed => {
                reconnects += 1;
                if reconnects > MAX_RECONNECTS {
                    return Err(
                        "I lost the connection. Your answers are saved, so you can start talking again.",
                    );
                }
                let dropped = event == Event::Closed;
                let mut fresh = handle.is_none();
                tracing::info!(session = %session.id, reconnects, resuming = !fresh, "reconnecting");
                call = match connect(app, session, handle.take()).await {
                    Ok(call) => call,
                    // The handle may have expired, so start fresh. Saved answers are in the session.
                    Err(_) => {
                        fresh = true;
                        connect(app, session, None).await?
                    }
                };
                // A fresh call knows nothing of this one, but the form's progress says where it was.
                if dropped || fresh {
                    let nudge = "[The connection dropped for a moment. Check get_form_status and carry on from there.]";
                    let _ = call.input.send(Input::Text(nudge.into())).await;
                }
                Ok(())
            }
        };
        if sent.is_err() {
            return Ok("browser left");
        }
    }
}

/// A one-off prompt when both sides go quiet: the agent stopped without asking anything, or the
/// user hasn't answered its question.
#[derive(Default)]
struct Nudge {
    at: Option<tokio::time::Instant>,
    used: bool,
    /// The agent's last turn asked a question.
    asked: bool,
}

impl Nudge {
    fn arm(&mut self, after: Duration, asked: bool) {
        if !self.used {
            self.at = Some(tokio::time::Instant::now() + after);
            self.asked = asked;
        }
    }

    /// The agent is talking again, so it doesn't need a prompt.
    fn cancel(&mut self) {
        self.at = None;
    }

    /// The user spoke, so a later silence may need a prompt again.
    fn reset(&mut self) {
        self.at = None;
        self.used = false;
    }

    fn fired(&mut self) {
        self.at = None;
        self.used = true;
    }

    async fn due(&self) {
        match self.at {
            Some(at) => tokio::time::sleep_until(at).await,
            None => std::future::pending().await,
        }
    }
}

/// What to tell a quiet agent, or nothing when the interview is over.
fn waiting(session: &Session, asked: bool) -> Option<String> {
    let progress = lock(&session.progress);
    tools::next(&progress).map(|f| {
        if asked {
            format!(
                "[The user hasn't answered for a while. Check they're still there, kindly and briefly, then repeat your question. If you had not asked one, ask: {}]",
                f.question
            )
        } else {
            format!(
                "[The user is waiting. Ask the next question: {}]",
                f.question
            )
        }
    })
}

/// Square brackets mark messages from the app, so typed text can't use them.
fn typed(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .take(1000)
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c => c,
        })
        .collect();
    (!text.trim().is_empty()).then(|| text.trim().to_owned())
}

async fn connect(
    app: &App,
    session: &Session,
    resume: Option<String>,
) -> Result<Call, &'static str> {
    let instructions = tools::instructions(&lock(&session.progress).form);
    let config = SessionConfig {
        instructions,
        tools: tools::declarations(),
        resumable: app.config.resume_calls,
        resume,
    };
    app.voice.connect(config).await.map_err(|error| {
        tracing::error!(%error, "could not start a voice session");
        "I couldn't reach the voice service. Please try again soon."
    })
}

async fn execute(app: &App, session: &Session, name: &str, args: &Value) -> (Value, Vec<Value>) {
    let start = Instant::now();
    let outcome = tools::run(app, session, name, args).await;
    let fields: Vec<&str> = outcome.changed.iter().map(|f| f.id.as_str()).collect();
    let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    // Field ids and results only. Answers are never logged.
    tracing::info!(session = %session.id, tool = name, ?fields, ok = outcome.ok(), ms, "tool call");
    let mut updates = vec![
        json!({ "type": "tool", "name": name, "fields": fields, "ok": outcome.ok(), "ms": ms }),
    ];
    updates.extend(
        outcome
            .changed
            .iter()
            .map(|f| json!({ "type": "field", "field": f })),
    );
    let asking = tools::next(&lock(&session.progress)).map(|f| f.id.clone());
    updates.push(json!({ "type": "asking", "field": asking }));
    if outcome.finished {
        updates.push(json!({ "type": "review" }));
    }
    (outcome.response, updates)
}
