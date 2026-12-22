//! A stand-in for the Gemini Live service, for tests and for running without a key.
//!
//! It speaks the same wire format and follows simple rules: record what the user types against
//! the next question, look things up when asked "what", and finish when nothing is left.

use base64::{Engine, prelude::BASE64_STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

/// Text that makes the mock drop the connection, to exercise resumption.
pub const DROP: &str = "please drop the connection";

/// Text that makes the mock end its turn without asking anything, as real models sometimes do.
pub const QUIET: &str = "please go quiet";

/// Starts the mock on a free local port and returns its base address.
pub async fn start() -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("ws://{}", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                if let Ok(socket) = accept_async(stream).await {
                    let mut agent = Agent { socket, calls: 0 };
                    let _ = agent.run().await;
                }
            });
        }
    });
    Ok(base)
}

struct Agent {
    socket: WebSocketStream<TcpStream>,
    calls: u32,
}

impl Agent {
    async fn send(&mut self, value: Value) -> Option<()> {
        // Binary frames, as the real service sends.
        self.socket
            .send(Message::binary(value.to_string()))
            .await
            .ok()
    }

    async fn receive(&mut self) -> Option<Value> {
        loop {
            match self.socket.next().await?.ok()? {
                Message::Text(t) => return serde_json::from_str(&t).ok(),
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }

    async fn run(&mut self) -> Option<()> {
        let setup = self.receive().await?;
        if !setup["setup"]["model"].as_str()?.starts_with("models/") {
            return None;
        }
        self.send(json!({ "setupComplete": {} })).await?;
        if setup["setup"].get("sessionResumption").is_some() {
            self.send(
                json!({ "sessionResumptionUpdate": { "newHandle": "mock-handle", "resumable": true } }),
            )
            .await?;
        }
        loop {
            let message = self.receive().await?;
            let Some(said) = message["clientContent"]["turns"][0]["parts"][0]["text"].as_str()
            else {
                continue;
            };
            if said == DROP {
                return self.socket.close(None).await.ok();
            }
            let reply = self.reply(said).await?;
            self.say(&reply).await?;
        }
    }

    async fn say(&mut self, text: &str) -> Option<()> {
        // A quarter second of quiet tone, so playback can be checked.
        let tone: Vec<u8> = (0..6000_u16)
            .flat_map(|i| ((f32::from(i) * 0.115).sin() * 1200.0).to_le_bytes_i16())
            .collect();
        self.send(
            json!({ "serverContent": { "modelTurn": { "parts": [{ "inlineData": {
            "mimeType": "audio/pcm;rate=24000", "data": BASE64_STANDARD.encode(tone) } }] } } }),
        )
        .await?;
        self.send(json!({ "serverContent": { "outputTranscription": { "text": text } } }))
            .await?;
        self.send(json!({ "serverContent": { "turnComplete": true } }))
            .await
    }

    async fn call(&mut self, name: &str, args: Value) -> Option<Value> {
        self.calls += 1;
        let id = format!("call-{}", self.calls);
        self.send(
            json!({ "toolCall": { "functionCalls": [{ "id": id, "name": name, "args": args }] } }),
        )
        .await?;
        loop {
            let message = self.receive().await?;
            let results = message["toolResponse"]["functionResponses"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(result) = results.iter().find(|r| r["id"] == *id) {
                return Some(result["response"].clone());
            }
        }
    }

    async fn reply(&mut self, said: &str) -> Option<String> {
        let status = self.call("get_form_status", json!({})).await?;
        let next = status["next"].clone();
        let ask = |field: &Value| {
            field["question"]
                .as_str()
                .unwrap_or("What else?")
                .to_owned()
        };
        if said == QUIET {
            return Some("Okay.".into());
        }
        if said.starts_with("[The user is waiting") {
            return Some(ask(&next));
        }
        if said.starts_with("[The user hasn't answered") {
            return Some(format!("Are you still there? {}", ask(&next)));
        }
        if said.starts_with('[') {
            return Some(format!(
                "Hi, I'll help you fill in this form. {}",
                ask(&next)
            ));
        }
        let lower = said.to_lowercase();
        if lower.starts_with("what") {
            let found = self
                .call("lookup_guidance", json!({ "query": said }))
                .await?;
            return Some(found["passages"][0]["text"].as_str().map_or_else(
                || "I don't know. The form's notes don't cover that.".into(),
                |t| {
                    format!(
                        "The form's notes on page {} say: {t}",
                        found["passages"][0]["page"]
                    )
                },
            ));
        }
        let Some(field) = next["id"].as_str() else {
            let done = self.call("finish_interview", json!({})).await?;
            return Some(if done["ok"] == true {
                "All done. Please check your answers.".into()
            } else {
                "Something is still missing.".into()
            });
        };
        let result = if lower == "skip" {
            self.call(
                "skip_field",
                json!({ "field_id": field, "reason": "user asked" }),
            )
            .await?
        } else {
            self.call("record_answer", json!({ "field_id": field, "value": said }))
                .await?
        };
        let status = self.call("get_form_status", json!({})).await?;
        if result["ok"] != true && status["next"]["id"] != *field {
            let moving_on = "Let's leave that one. You can type it when you check your answers.";
            if status["next"].is_null() {
                self.call("finish_interview", json!({})).await?;
                return Some(moving_on.into());
            }
            return Some(format!("{moving_on} {}", ask(&status["next"])));
        }
        if result["ok"] != true {
            return Some(format!(
                "{} Could you say it again?",
                result["error"].as_str().unwrap_or("That didn't work.")
            ));
        }
        // A saved answer names the next question, so the agent needn't remember it.
        if result["next"].is_null() {
            self.call("finish_interview", json!({})).await?;
            return Some("Thanks, that's everything. Please check your answers.".into());
        }
        Some(format!("Thanks. {}", ask(&result["next"])))
    }
}

trait Sample {
    fn to_le_bytes_i16(self) -> [u8; 2];
}

impl Sample for f32 {
    fn to_le_bytes_i16(self) -> [u8; 2] {
        (self as i16).to_le_bytes()
    }
}
