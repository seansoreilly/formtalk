use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::AtomicBool},
    time::{Duration, Instant},
};

use docintel::{Analysis, Analyzer};
use formschema::{Form, TextModel};
use live::VoiceAgent;
use rag::{Embedder, Index};
use tokio::sync::{RwLock, Semaphore};
use uuid::Uuid;

use crate::config::Config;

const GEMINI_HTTP: &str = "https://generativelanguage.googleapis.com";

pub struct App {
    pub config: Config,
    pub analyzer: Option<Arc<dyn Analyzer>>,
    pub text: Option<Arc<dyn TextModel>>,
    pub embedder: Option<Arc<dyn Embedder>>,
    pub voice: Arc<dyn VoiceAgent>,
    /// No Gemini key: the scripted stand-in is answering.
    pub practice: bool,
    pub voice_slots: Arc<Semaphore>,
    sessions: Mutex<HashMap<Uuid, Arc<Session>>>,
    uploads: Mutex<HashMap<IpAddr, Vec<Instant>>>,
}

/// One uploaded form. Held in memory only.
pub struct Session {
    pub id: Uuid,
    pub created: Instant,
    pub original: Vec<u8>,
    pub progress: Mutex<Progress>,
    pub guidance: RwLock<Index>,
    pub in_call: AtomicBool,
}

pub struct Progress {
    pub form: Form,
    /// Labels are still being improved in the background.
    pub reading: bool,
    pub notices: Vec<String>,
    /// Failed attempts by field.
    pub attempts: HashMap<String, u32>,
}

/// A panic elsewhere must not lock everyone out.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub async fn new(config: Config) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?;
        let practice = config.gemini_key.is_none();
        let mut text: Option<Arc<dyn TextModel>> = None;
        let mut embedder: Option<Arc<dyn Embedder>> = None;
        let mut base = live::gemini::PUBLIC_BASE.to_owned();
        if let Some(key) = config.gemini_key.clone() {
            let (http, base) = (http.clone(), GEMINI_HTTP.to_owned());
            text = Some(Arc::new(formschema::Gemini {
                http: http.clone(),
                base: base.clone(),
                model: config.text_model.clone(),
                key: key.clone(),
            }));
            embedder = Some(Arc::new(rag::Gemini {
                http,
                base,
                model: config.embed_model.clone(),
                key,
            }));
        } else {
            base = live::mock::start().await?;
            tracing::warn!("no GEMINI_API_KEY: running in practice mode with a scripted agent");
        }
        let voice = Arc::new(live::gemini::Gemini {
            base,
            model: config.live_model.clone(),
            voice: config.live_voice.clone(),
            key: config.gemini_key.clone().unwrap_or_default(),
        });
        let analyzer: Option<Arc<dyn Analyzer>> = match &config.di {
            Some((endpoint, key)) => {
                Some(Arc::new(docintel::Client::new(http, endpoint, key.clone())))
            }
            None if practice => Some(Arc::new(SampleLayout)),
            None => None,
        };
        Ok(Arc::new(Self {
            analyzer,
            text,
            embedder,
            voice,
            practice,
            voice_slots: Arc::new(Semaphore::new(config.max_voice_sessions)),
            sessions: Mutex::default(),
            uploads: Mutex::default(),
            config,
        }))
    }

    pub fn insert(&self, session: Arc<Session>) {
        lock(&self.sessions).insert(session.id, session);
    }

    pub fn session(&self, id: Uuid) -> Option<Arc<Session>> {
        lock(&self.sessions)
            .get(&id)
            .filter(|s| s.created.elapsed() < self.config.session_ttl)
            .cloned()
    }

    pub fn remove(&self, id: Uuid) {
        lock(&self.sessions).remove(&id);
    }

    /// Forgets expired sessions and old upload counts.
    pub fn sweep(&self) {
        lock(&self.sessions).retain(|_, s| s.created.elapsed() < self.config.session_ttl);
        lock(&self.uploads).retain(|_, times| times.iter().any(|t| t.elapsed() < UPLOAD_WINDOW));
    }

    pub fn allow_upload(&self, from: IpAddr) -> bool {
        let mut uploads = lock(&self.uploads);
        let times = uploads.entry(from).or_default();
        times.retain(|t| t.elapsed() < UPLOAD_WINDOW);
        let allowed = times.len() < self.config.uploads_per_ten_minutes;
        if allowed {
            times.push(Instant::now());
        }
        allowed
    }
}

const UPLOAD_WINDOW: Duration = Duration::from_secs(600);

/// In practice mode, knows the layout of the bundled claim form and nothing else.
struct SampleLayout;

#[async_trait::async_trait]
impl Analyzer for SampleLayout {
    async fn analyze(&self, pdf: &[u8], _: u32) -> Result<Analysis, docintel::Error> {
        const SCAN: &[u8] = include_bytes!("../../../samples/insurance-claim-scanned.pdf");
        const FLAT: &[u8] = include_bytes!("../../../samples/insurance-claim-flat.pdf");
        const LAYOUT: &str = include_str!("../../../samples/insurance-claim.layout.synthetic.json");
        if pdf != SCAN && pdf != FLAT {
            return Err(docintel::Error::Failed("not set up".into()));
        }
        serde_json::from_str(LAYOUT).map_err(|e| docintel::Error::Failed(e.to_string()))
    }
}
