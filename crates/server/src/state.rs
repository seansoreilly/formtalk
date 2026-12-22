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
use tokio::sync::{RwLock, Semaphore, watch};
use uuid::Uuid;

use crate::config::Config;

const GEMINI_HTTP: &str = "https://generativelanguage.googleapis.com";

/// When each address last did something we limit.
type Recent = HashMap<IpAddr, Vec<Instant>>;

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
    uploads: Mutex<Recent>,
    wrong_codes: Mutex<Recent>,
}

/// One uploaded form. Held in memory only.
pub struct Session {
    pub id: Uuid,
    pub created: Instant,
    /// When the form was last looked at, answered or talked about.
    pub used: Mutex<Instant>,
    pub original: Vec<u8>,
    pub progress: Mutex<Progress>,
    pub guidance: RwLock<Index>,
    pub in_call: AtomicBool,
    /// Ends any call when the form is deleted.
    pub deleted: watch::Sender<bool>,
}

impl Session {
    pub fn touch(&self) {
        *lock(&self.used) = Instant::now();
    }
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
            wrong_codes: Mutex::default(),
            config,
        }))
    }

    pub fn insert(&self, session: Arc<Session>) {
        lock(&self.sessions).insert(session.id, session);
    }

    /// Finds a live form and marks it as used.
    pub fn session(&self, id: Uuid) -> Option<Arc<Session>> {
        let session = lock(&self.sessions)
            .get(&id)
            .filter(|s| self.alive(s))
            .cloned()?;
        session.touch();
        Some(session)
    }

    fn alive(&self, session: &Session) -> bool {
        session.created.elapsed() < self.config.session_max
            && lock(&session.used).elapsed() < self.config.session_ttl
    }

    pub fn remove(&self, id: Uuid) {
        if let Some(session) = lock(&self.sessions).remove(&id) {
            session.deleted.send_replace(true);
        }
    }

    /// Forgets expired sessions and old upload counts.
    pub fn sweep(&self) {
        lock(&self.sessions).retain(|_, s| {
            let keep = self.alive(s);
            if !keep {
                s.deleted.send_replace(true);
            }
            keep
        });
        for recent in [&self.uploads, &self.wrong_codes] {
            lock(recent).retain(|_, times| times.iter().any(|t| t.elapsed() < WINDOW));
        }
    }

    pub fn allow_upload(&self, from: IpAddr) -> bool {
        let mut uploads = lock(&self.uploads);
        let allowed = count(&mut uploads, from) < self.config.uploads_per_ten_minutes;
        if allowed {
            uploads.entry(from).or_default().push(Instant::now());
        }
        allowed
    }

    /// Checks the access code, and stops listening to an address that keeps guessing.
    pub fn check_code(&self, from: IpAddr, code: &str) -> Result<(), &'static str> {
        let Some(wanted) = &self.config.access_code else {
            return Ok(());
        };
        if code.trim().is_empty() {
            return Err("Please enter the access code first.");
        }
        let mut wrong = lock(&self.wrong_codes);
        if count(&mut wrong, from) >= MAX_WRONG_CODES {
            return Err("Too many wrong access codes. Please try again in ten minutes.");
        }
        if same(wanted, code.trim()) {
            return Ok(());
        }
        wrong.entry(from).or_default().push(Instant::now());
        Err("That access code isn't right.")
    }
}

const WINDOW: Duration = Duration::from_secs(600);
const MAX_WRONG_CODES: usize = 10;

fn count(recent: &mut Recent, from: IpAddr) -> usize {
    recent.get_mut(&from).map_or(0, |times| {
        times.retain(|t| t.elapsed() < WINDOW);
        times.len()
    })
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// In practice mode, knows the layout of the bundled claim form and nothing else.
struct SampleLayout;

#[async_trait::async_trait]
impl Analyzer for SampleLayout {
    async fn analyze(&self, pdf: &[u8], _: u32) -> Result<Analysis, docintel::Error> {
        const SCAN: &[u8] = include_bytes!("../../../samples/insurance-claim-scanned.pdf");
        const FLAT: &[u8] = include_bytes!("../../../samples/insurance-claim-flat.pdf");
        const LAYOUT: &str = include_str!("../../../samples/insurance-claim.layout.synthetic.json");
        if pdf != SCAN && pdf != FLAT {
            return Err(docintel::Error::NotSetUp);
        }
        serde_json::from_str(LAYOUT).map_err(|e| docintel::Error::Failed(e.to_string()))
    }
}
