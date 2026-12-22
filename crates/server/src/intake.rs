//! Turns an upload into a session, then improves it in the background.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use docintel::Analysis;
use formschema::Form;
use rag::{Block, Index};
use tokio::sync::RwLock;

use crate::state::{App, Progress, Session, lock};

/// Fillable forms already work, so better labels are not worth a long wait.
const PATIENCE: Duration = Duration::from_secs(25);

pub fn begin(app: &Arc<App>, pdf: Vec<u8>) -> Result<Arc<Session>, formschema::Error> {
    let doc = formschema::open(&pdf, app.config.max_pages)?;
    let form = formschema::read(&doc);
    let pages = formschema::page_text(&doc);
    let session = Arc::new(Session {
        id: form.form_id,
        created: Instant::now(),
        used: Mutex::new(Instant::now()),
        original: pdf,
        progress: Mutex::new(Progress {
            form,
            reading: true,
            notices: Vec::new(),
            attempts: Default::default(),
        }),
        guidance: RwLock::default(),
        in_call: false.into(),
        deleted: Default::default(),
    });
    app.insert(session.clone());
    let work = tokio::spawn(improve(app.clone(), session.clone(), doc, pages));
    let watched = session.clone();
    tokio::spawn(async move {
        if work.await.is_err() {
            // The form's own questions still work, so don't leave the page waiting.
            tracing::error!(session = %watched.id, "improving the form failed");
            lock(&watched.progress).reading = false;
        }
    });
    Ok(session)
}

async fn improve(
    app: Arc<App>,
    session: Arc<Session>,
    doc: lopdf::Document,
    pages: Vec<(u32, String)>,
) {
    let mut form = lock(&session.progress).form.clone();
    let fillable = !form.fields.is_empty();
    let mut notices = Vec::new();
    if formschema::cut_off(&session.original) {
        notices.push("This file looks incomplete, so some questions may be missing.".into());
    }

    let seen = analyze(&app, &session, &mut notices, pages.len(), fillable).await;
    if let Some(seen) = &seen {
        formschema::merge(&mut form, &doc, seen);
    }
    let guidance = async {
        let chunks = rag::chunk(&guidance_blocks(&pages, seen.as_ref()));
        Index::build(chunks, app.embedder.as_deref()).await
    };
    let tidy = async {
        if let Some(model) = &app.text
            && let Err(error) = formschema::tidy(&mut form, model.as_ref()).await
        {
            tracing::warn!(%error, "keeping the form's own wording");
        }
    };
    let (index, ()) = tokio::join!(guidance, async {
        tokio::time::timeout(PATIENCE, tidy).await.unwrap_or(())
    });
    if form.fields.is_empty() && seen.is_some() {
        notices.push("I couldn't find any questions to fill in on this form.".into());
    }
    if formschema::unlabelled(&form) {
        notices.push("This form doesn't name its questions, so some may not make sense. Check each one against the form.".into());
    }
    tracing::info!(session = %session.id, fields = form.fields.len(), guidance = index.len(), "form ready");
    *session.guidance.write().await = index;
    let mut progress = lock(&session.progress);
    progress.form = form;
    progress.notices = notices;
    progress.reading = false;
}

async fn analyze(
    app: &App,
    session: &Session,
    notices: &mut Vec<String>,
    pages: usize,
    fillable: bool,
) -> Option<Analysis> {
    const NOT_SET_UP: &str = "This form has no fillable fields. Reading it needs Azure Document Intelligence, which isn't set up here.";
    let Some(analyzer) = &app.analyzer else {
        if !fillable {
            notices.push(NOT_SET_UP.into());
        }
        return None;
    };
    if session.original.len() > app.config.di_max_bytes {
        notices.push("This file is too large for me to read its printed labels.".into());
        return None;
    }
    let limit = app.config.di_max_pages;
    let count = u32::try_from(pages).unwrap_or(limit).min(limit);
    let patience = if fillable {
        PATIENCE
    } else {
        Duration::from_secs(90)
    };
    match tokio::time::timeout(patience, analyzer.analyze(&session.original, count)).await {
        Ok(Ok(seen)) => {
            if pages > count as usize {
                notices.push(format!(
                    "I read the printed labels on the first {count} of {pages} pages only."
                ));
            }
            Some(seen)
        }
        Ok(Err(docintel::Error::NotSetUp)) => {
            if !fillable {
                notices.push(NOT_SET_UP.into());
            }
            None
        }
        Ok(Err(error)) => {
            tracing::warn!(%error, "layout analysis failed");
            if !fillable {
                notices.push(
                    "I couldn't read this form. Forms with fillable fields will still work.".into(),
                );
            }
            None
        }
        Err(_) => {
            tracing::warn!("layout analysis was too slow");
            if !fillable {
                notices.push("Reading this form took too long. Please try again.".into());
            }
            None
        }
    }
}

/// Prefers text stored in the PDF, and uses recognised text for scanned pages.
fn guidance_blocks(pages: &[(u32, String)], seen: Option<&Analysis>) -> Vec<Block> {
    let mut out = Vec::new();
    for (page, text) in pages {
        if !text.trim().is_empty() {
            out.extend(rag::blocks(*page, text));
            continue;
        }
        let paragraphs = seen.into_iter().flat_map(|s| &s.paragraphs);
        out.extend(
            paragraphs
                .filter(|p| {
                    p.bounding_regions
                        .first()
                        .is_some_and(|r| r.page_number == *page)
                })
                .map(|p| Block {
                    page: *page,
                    heading: matches!(p.role.as_deref(), Some("title" | "sectionHeading")),
                    text: p.content.clone(),
                }),
        );
    }
    out
}

/// Whether every required field has a valid answer, or was left blank on purpose.
pub fn complete(form: &Form) -> bool {
    form.fields
        .iter()
        .all(|f| !f.required || f.value.is_some() || f.status == formschema::Status::Skipped)
}
