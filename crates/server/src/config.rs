use std::{env, net::SocketAddr, path::PathBuf, str::FromStr, time::Duration};

/// Settings, read from the environment. Defaults suit running on your own machine.
#[derive(Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub web_dir: PathBuf,
    pub samples_dir: PathBuf,
    pub gemini_key: Option<String>,
    pub live_model: String,
    pub live_voice: Option<String>,
    pub text_model: String,
    pub embed_model: String,
    pub di: Option<(String, String)>,
    pub di_max_pages: u32,
    pub di_max_bytes: usize,
    pub access_code: Option<String>,
    pub max_pages: usize,
    pub max_bytes: usize,
    pub max_voice_sessions: usize,
    pub max_voice_time: Duration,
    /// How long to wait, after the agent stops without asking anything, before prompting it.
    pub nudge_after: Duration,
    /// How long to wait for an answer to a question before checking the user is still there.
    pub check_in_after: Duration,
    /// A form is deleted once it has gone unused this long.
    pub session_ttl: Duration,
    /// Or once it is this old, however much it is used.
    pub session_max: Duration,
    pub uploads_per_ten_minutes: usize,
    /// Let a dropped call carry on where it was. Google then keeps the conversation for up to 24 hours.
    pub resume_calls: bool,
    /// Read the caller's address from `X-Forwarded-For`. Only safe behind a proxy that sets it.
    pub trust_proxy: bool,
}

fn var(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn parsed<T: FromStr>(name: &str, default: T) -> T {
    var(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            listen: parsed("LISTEN", SocketAddr::from(([127, 0, 0, 1], 8080))),
            web_dir: parsed("WEB_DIR", "web/dist".into()),
            samples_dir: parsed("SAMPLES_DIR", "samples".into()),
            gemini_key: var("GEMINI_API_KEY"),
            live_model: parsed("GEMINI_LIVE_MODEL", "gemini-live-1".into()),
            live_voice: var("GEMINI_LIVE_VOICE"),
            text_model: parsed("GEMINI_TEXT_MODEL", "gemini-3.5-flash-lite".into()),
            embed_model: parsed("GEMINI_EMBED_MODEL", "gemini-embedding-2".into()),
            di: var("AZURE_DI_ENDPOINT").zip(var("AZURE_DI_KEY")),
            di_max_pages: parsed("DI_MAX_PAGES", 2),
            di_max_bytes: parsed("DI_MAX_MB", 4) * 1024 * 1024,
            access_code: var("ACCESS_CODE"),
            max_pages: 10,
            max_bytes: 10 * 1024 * 1024,
            max_voice_sessions: parsed("MAX_VOICE_SESSIONS", 3),
            max_voice_time: Duration::from_secs(parsed("MAX_VOICE_MINUTES", 10) * 60),
            nudge_after: Duration::from_secs(parsed("NUDGE_SECONDS", 6)),
            check_in_after: Duration::from_secs(parsed("CHECK_IN_SECONDS", 20)),
            session_ttl: Duration::from_secs(30 * 60),
            session_max: Duration::from_secs(2 * 60 * 60),
            uploads_per_ten_minutes: parsed("UPLOADS_PER_TEN_MINUTES", 10),
            trust_proxy: parsed("TRUST_PROXY", false),
            resume_calls: parsed("GEMINI_RESUME_CALLS", false),
        }
    }
}
