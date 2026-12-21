//! Real-time voice sessions. [`VoiceAgent`] hides the provider, so another one can be added as a module.

pub mod gemini;
pub mod mock;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the arguments, if there are any.
    pub parameters: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionConfig {
    pub instructions: String,
    pub tools: Vec<Tool>,
    /// Ask for [`Event::Resumable`] handles. The provider then keeps the conversation for a while.
    pub resumable: bool,
    /// Handle from an earlier [`Event::Resumable`].
    pub resume: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// 16 kHz, 16-bit little-endian mono.
    Audio(Vec<u8>),
    /// The microphone was turned off.
    AudioEnd,
    Text(String),
    ToolResults(Vec<ToolResult>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub id: String,
    pub name: String,
    pub response: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// 24 kHz, 16-bit little-endian mono.
    Audio(Vec<u8>),
    UserSaid(String),
    AgentSaid(String),
    /// The user spoke over the agent. Stop playback.
    Interrupted,
    TurnComplete,
    ToolCalls(Vec<ToolCall>),
    ToolsCancelled(Vec<String>),
    Resumable(String),
    /// The provider will drop this connection soon.
    GoingAway,
    Closed,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Carries no detail because the address contains the API key.
    #[error("could not reach the voice service")]
    Connect,
    #[error("the voice service refused the connection (HTTP {0})")]
    Refused(u16),
    #[error("the voice service rejected the session settings")]
    Setup,
    #[error("the voice service took too long to answer")]
    Timeout,
}

pub struct Session {
    pub input: mpsc::Sender<Input>,
    pub events: mpsc::Receiver<Event>,
}

#[async_trait]
pub trait VoiceAgent: Send + Sync {
    async fn connect(&self, config: SessionConfig) -> Result<Session, Error>;
}
