//! Gemini Live over `BidiGenerateContent`. All wire details live in this file.

use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine, prelude::BASE64_STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::Instant};
use tokio_tungstenite::{connect_async, tungstenite};
use tungstenite::Message;

use crate::{Error, Event, Input, Session, SessionConfig, ToolCall, VoiceAgent};

pub const PUBLIC_BASE: &str = "wss://generativelanguage.googleapis.com";
const PATH: &str = "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The service closes sessions after 120 seconds without a client message, and pings don't count.
const KEEPALIVE: Duration = Duration::from_secs(60);

pub struct Gemini {
    pub base: String,
    pub model: String,
    pub voice: Option<String>,
    pub key: String,
}

#[async_trait]
impl VoiceAgent for Gemini {
    async fn connect(&self, config: SessionConfig) -> Result<Session, Error> {
        tokio::time::timeout(CONNECT_TIMEOUT, self.open(config))
            .await
            .map_err(|_| Error::Timeout)?
    }
}

impl Gemini {
    async fn open(&self, config: SessionConfig) -> Result<Session, Error> {
        let url = format!("{}{PATH}?key={}", self.base, self.key);
        let (mut socket, _) = connect_async(url).await.map_err(|e| match e {
            tungstenite::Error::Http(response) => Error::Refused(response.status().as_u16()),
            _ => Error::Connect,
        })?;
        socket
            .send(text(&self.setup(&config)))
            .await
            .map_err(|_| Error::Connect)?;
        loop {
            match socket.next().await {
                Some(Ok(Message::Close(frame))) => {
                    let code = frame.map(|f| u16::from(f.code));
                    tracing::warn!(?code, "voice service closed during setup");
                    return Err(Error::Setup);
                }
                Some(Ok(message)) => {
                    if parse(&message).is_some_and(|m| m.setup_complete.is_some()) {
                        break;
                    }
                }
                _ => return Err(Error::Setup),
            }
        }

        let (input, mut inputs) = mpsc::channel::<Input>(64);
        let (events, receiver) = mpsc::channel(256);
        tokio::spawn(async move {
            let mut quiet_until = Instant::now() + KEEPALIVE;
            'session: loop {
                tokio::select! {
                    next = inputs.recv() => {
                        let Some(next) = next else { break };
                        if socket.send(text(&encode(next))).await.is_err() {
                            break;
                        }
                        quiet_until = Instant::now() + KEEPALIVE;
                    }
                    () = tokio::time::sleep_until(quiet_until) => {
                        // A tenth of a second of silence.
                        if socket.send(text(&encode(Input::Audio(vec![0; 3200])))).await.is_err() {
                            break;
                        }
                        quiet_until = Instant::now() + KEEPALIVE;
                    }
                    message = socket.next() => {
                        let message = match message {
                            Some(Ok(Message::Close(frame))) => {
                                let code = frame.map(|f| u16::from(f.code));
                                tracing::info!(?code, "voice connection closed");
                                break;
                            }
                            Some(Ok(message)) => message,
                            _ => break,
                        };
                        for event in parse(&message).map(decode).unwrap_or_default() {
                            if events.send(event).await.is_err() {
                                break 'session;
                            }
                        }
                    }
                }
            }
            let _ = events.send(Event::Closed).await;
            let _ = socket.close(None).await;
        });
        Ok(Session {
            input,
            events: receiver,
        })
    }

    fn setup(&self, config: &SessionConfig) -> Value {
        let tools: Vec<Value> = config
            .tools
            .iter()
            .map(|t| {
                // Blocking makes the agent wait for the result before it speaks again.
                let mut tool =
                    json!({ "name": t.name, "description": t.description, "behavior": "BLOCKING" });
                if let Some(parameters) = &t.parameters {
                    tool["parameters"] = parameters.clone();
                }
                tool
            })
            .collect();
        let mut generation = json!({ "responseModalities": ["AUDIO"] });
        if let Some(voice) = &self.voice {
            generation["speechConfig"] =
                json!({ "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": voice } } });
        }
        let mut setup = json!({ "setup": {
            "model": format!("models/{}", self.model),
            "generationConfig": generation,
            "systemInstruction": { "parts": [{ "text": config.instructions }] },
            "tools": [{ "functionDeclarations": tools }],
            "inputAudioTranscription": {},
            "outputAudioTranscription": {},
            "contextWindowCompression": { "slidingWindow": {} },
        }});
        // Asking for this at all makes Google keep the conversation, sound included, for up to 24 hours.
        if config.resumable || config.resume.is_some() {
            setup["setup"]["sessionResumption"] = config
                .resume
                .as_ref()
                .map_or_else(|| json!({}), |h| json!({ "handle": h }));
        }
        setup
    }
}

fn text(value: &Value) -> Message {
    Message::text(value.to_string())
}

fn encode(input: Input) -> Value {
    match input {
        Input::Audio(pcm) => {
            json!({ "realtimeInput": { "audio": { "data": BASE64_STANDARD.encode(pcm), "mimeType": "audio/pcm;rate=16000" } } })
        }
        Input::AudioEnd => json!({ "realtimeInput": { "audioStreamEnd": true } }),
        Input::Text(said) => {
            json!({ "clientContent": { "turns": [{ "role": "user", "parts": [{ "text": said }] }], "turnComplete": true } })
        }
        Input::ToolResults(results) => {
            let responses: Vec<Value> = results
                .into_iter()
                .map(|r| json!({ "id": r.id, "name": r.name, "response": r.response }))
                .collect();
            json!({ "toolResponse": { "functionResponses": responses } })
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ServerMessage {
    setup_complete: Option<Value>,
    server_content: Option<ServerContent>,
    tool_call: Option<ToolCallMessage>,
    tool_call_cancellation: Option<Cancellation>,
    go_away: Option<Value>,
    session_resumption_update: Option<Resumption>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ServerContent {
    model_turn: Option<Turn>,
    interrupted: bool,
    turn_complete: bool,
    input_transcription: Option<Transcription>,
    output_transcription: Option<Transcription>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Turn {
    parts: Vec<Part>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Part {
    inline_data: Option<Blob>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Blob {
    data: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Transcription {
    text: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ToolCallMessage {
    function_calls: Vec<FunctionCall>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FunctionCall {
    id: String,
    name: String,
    args: Value,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Cancellation {
    ids: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Resumption {
    new_handle: String,
    resumable: bool,
}

/// The service sends JSON in both text and binary frames.
fn parse(message: &Message) -> Option<ServerMessage> {
    let bytes: &[u8] = match message {
        Message::Text(t) => t.as_bytes(),
        Message::Binary(b) => b,
        _ => return None,
    };
    serde_json::from_slice(bytes)
        .inspect_err(|e| {
            tracing::warn!(
                line = e.line(),
                column = e.column(),
                "unreadable voice service message"
            )
        })
        .ok()
}

fn decode(message: ServerMessage) -> Vec<Event> {
    let mut out = Vec::new();
    if let Some(update) = message
        .session_resumption_update
        .filter(|u| u.resumable && !u.new_handle.is_empty())
    {
        out.push(Event::Resumable(update.new_handle));
    }
    if let Some(content) = message.server_content {
        if content.interrupted {
            out.push(Event::Interrupted);
        }
        if let Some(t) = content.input_transcription.filter(|t| !t.text.is_empty()) {
            out.push(Event::UserSaid(t.text));
        }
        if let Some(t) = content.output_transcription.filter(|t| !t.text.is_empty()) {
            out.push(Event::AgentSaid(t.text));
        }
        let blobs = content
            .model_turn
            .into_iter()
            .flat_map(|t| t.parts)
            .filter_map(|p| p.inline_data);
        out.extend(
            blobs
                .filter_map(|b| BASE64_STANDARD.decode(b.data).ok())
                .map(Event::Audio),
        );
        if content.turn_complete {
            out.push(Event::TurnComplete);
        }
    }
    if let Some(cancelled) = message.tool_call_cancellation {
        out.push(Event::ToolsCancelled(cancelled.ids));
    }
    if let Some(call) = message.tool_call {
        out.push(Event::ToolCalls(
            call.function_calls
                .into_iter()
                .map(|c| ToolCall {
                    id: c.id,
                    name: c.name,
                    args: c.args,
                })
                .collect(),
        ));
    }
    if message.go_away.is_some() {
        out.push(Event::GoingAway);
    }
    out
}
