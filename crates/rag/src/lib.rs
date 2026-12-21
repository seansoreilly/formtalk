//! Finds passages in a form's own guidance notes.

use std::collections::HashSet;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// About 300 tokens.
const MAX_CHARS: usize = 1200;
/// Shorter blocks are form labels, not guidance.
const MIN_CHARS: usize = 40;
const MIN_COSINE: f32 = 0.5;
const RESULTS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub page: u32,
    pub heading: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chunk {
    pub page: u32,
    pub heading: String,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
#[error("could not create embeddings: {0}")]
pub struct Error(String);

#[async_trait]
pub trait Embedder: Send + Sync {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, Error>;
}

/// Splits extracted page text into headings and paragraphs.
pub fn blocks(page: u32, text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let starts_upper = line.chars().next().is_some_and(char::is_uppercase);
        let continues = out
            .last()
            .is_some_and(|b| !b.heading && !b.text.ends_with(['.', '?', '!', ':']));
        let heading =
            starts_upper && !continues && line.len() < 60 && !line.ends_with(['.', '?', '!', ',']);
        match out.last_mut() {
            Some(last) if !heading && !last.heading => {
                last.text.push(' ');
                last.text.push_str(line);
            }
            _ => out.push(Block {
                page,
                heading,
                text: line.to_owned(),
            }),
        }
    }
    out
}

pub fn chunk(blocks: &[Block]) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = Vec::new();
    let mut heading = String::new();
    for block in blocks {
        if block.heading {
            heading.clone_from(&block.text);
            continue;
        }
        if block.text.len() < MIN_CHARS {
            continue;
        }
        let mut text = String::new();
        for sentence in block.text.split_inclusive(". ") {
            if !text.is_empty() && text.len() + sentence.len() > MAX_CHARS {
                out.push(Chunk {
                    page: block.page,
                    heading: heading.clone(),
                    text: std::mem::take(&mut text).trim().to_owned(),
                });
            }
            text.push_str(sentence);
        }
        out.push(Chunk {
            page: block.page,
            heading: heading.clone(),
            text: text.trim().to_owned(),
        });
    }
    out
}

/// Searches by meaning when embeddings are available, and by shared words otherwise.
#[derive(Default)]
pub struct Index {
    chunks: Vec<Chunk>,
    vectors: Option<Vec<Vec<f32>>>,
}

impl Index {
    pub async fn build(chunks: Vec<Chunk>, embedder: Option<&dyn Embedder>) -> Self {
        let mut vectors = None;
        if let Some(embedder) = embedder.filter(|_| !chunks.is_empty()) {
            let texts: Vec<String> = chunks
                .iter()
                .map(|c| format!("title: {} | text: {}", c.heading, c.text))
                .collect();
            vectors = embedder
                .embed(&texts)
                .await
                .ok()
                .filter(|v| v.len() == chunks.len());
        }
        Self { chunks, vectors }
    }

    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub async fn search(&self, query: &str, embedder: Option<&dyn Embedder>) -> Vec<Chunk> {
        if let (Some(vectors), Some(embedder)) = (&self.vectors, embedder)
            && let Ok(found) = embedder
                .embed(&[format!("task: search result | query: {query}")])
                .await
            && let Some(q) = found.first()
        {
            return self.best(vectors.iter().map(|v| cosine(q, v)), MIN_COSINE);
        }
        let wanted = keywords(query);
        let sets: Vec<HashSet<String>> = self
            .chunks
            .iter()
            .map(|c| keywords(&format!("{} {}", c.heading, c.text)))
            .collect();
        // Words found in fewer passages say more about which one is wanted.
        let weight = |w: &String| 1.0 / sets.iter().filter(|s| s.contains(w)).count().max(1) as f32;
        self.best(
            sets.iter()
                .map(|s| wanted.intersection(s).map(weight).sum()),
            0.01,
        )
    }

    fn best(&self, scores: impl Iterator<Item = f32>, least: f32) -> Vec<Chunk> {
        let mut ranked: Vec<(f32, &Chunk)> = scores
            .zip(&self.chunks)
            .filter(|(s, _)| *s >= least)
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        ranked
            .into_iter()
            .take(RESULTS)
            .map(|(_, c)| c.clone())
            .collect()
    }
}

fn keywords(text: &str) -> HashSet<String> {
    const COMMON: [&str; 24] = [
        "the", "and", "you", "your", "for", "what", "does", "this", "that", "mean", "with", "from",
        "are", "can", "how", "which", "who", "where", "should", "have", "need", "will", "they",
        "when",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 && !COMMON.contains(w))
        .map(|w| {
            w.strip_suffix('s')
                .filter(|w| w.len() > 3)
                .unwrap_or(w)
                .to_owned()
        })
        .collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let size = norm(a) * norm(b);
    if a.len() != b.len() || size == 0.0 {
        0.0
    } else {
        dot / size
    }
}

pub struct Gemini {
    pub http: reqwest::Client,
    pub base: String,
    pub model: String,
    pub key: String,
}

#[derive(Deserialize)]
struct Embeddings {
    embeddings: Vec<Embedding>,
}

#[derive(Deserialize)]
struct Embedding {
    values: Vec<f32>,
}

#[async_trait]
impl Embedder for Gemini {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, Error> {
        let model = format!("models/{}", self.model);
        let requests: Vec<_> = texts
            .iter()
            .map(|t| json!({ "model": model, "content": { "parts": [{ "text": t }] } }))
            .collect();
        let failed = |e: reqwest::Error| Error(e.without_url().to_string());
        let reply: Embeddings = self
            .http
            .post(format!("{}/v1beta/{model}:batchEmbedContents", self.base))
            .header("x-goog-api-key", &self.key)
            .json(&json!({ "requests": requests }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?
            .json()
            .await
            .map_err(failed)?;
        Ok(reply.embeddings.into_iter().map(|e| e.values).collect())
    }
}
