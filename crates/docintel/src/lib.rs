//! Client for Azure AI Document Intelligence `prebuilt-layout`.

use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;

const API_VERSION: &str = "2024-11-30";
/// The service asks clients not to poll more often than this.
const MIN_POLL: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Document Intelligence is not set up")]
    NotSetUp,
    #[error("Document Intelligence request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Document Intelligence returned status {0}")]
    Status(u16),
    #[error("Document Intelligence did not return a usable result address")]
    Location,
    #[error("Document Intelligence could not read the form ({0})")]
    Failed(String),
    #[error("Document Intelligence took too long")]
    Timeout,
}

#[async_trait]
pub trait Analyzer: Send + Sync {
    async fn analyze(&self, pdf: &[u8], pages: u32) -> Result<Analysis, Error>;
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Analysis {
    pub pages: Vec<Page>,
    pub paragraphs: Vec<Paragraph>,
    pub key_value_pairs: Vec<KeyValuePair>,
}

/// Lengths are in inches for PDFs, measured from the top left of the page as displayed.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Page {
    pub page_number: u32,
    pub width: f32,
    pub height: f32,
    pub unit: String,
    pub lines: Vec<Line>,
    pub selection_marks: Vec<SelectionMark>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Line {
    pub content: String,
    pub polygon: Vec<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SelectionMark {
    pub state: String,
    pub polygon: Vec<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paragraph {
    pub role: Option<String>,
    pub content: String,
    pub bounding_regions: Vec<Region>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Region {
    pub page_number: u32,
    pub polygon: Vec<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct KeyValuePair {
    pub key: Element,
    pub value: Option<Element>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Element {
    pub content: String,
    pub bounding_regions: Vec<Region>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Operation {
    status: String,
    analyze_result: Option<Analysis>,
    error: Option<OperationError>,
}

#[derive(Deserialize)]
struct OperationError {
    #[serde(default)]
    code: String,
}

pub struct Client {
    http: reqwest::Client,
    endpoint: String,
    key: String,
}

impl Client {
    pub fn new(http: reqwest::Client, endpoint: &str, key: String) -> Self {
        Self {
            http,
            endpoint: endpoint.trim_end_matches('/').to_owned(),
            key,
        }
    }

    async fn poll(&self, location: &str) -> Result<Analysis, Error> {
        let mut wait = MIN_POLL;
        loop {
            tokio::time::sleep(wait).await;
            let response = self
                .http
                .get(location)
                .header("Ocp-Apim-Subscription-Key", &self.key)
                .send()
                .await?;
            wait = retry_after(&response);
            if response.status().as_u16() == 429 {
                continue;
            }
            let operation: Operation = read(response).await?;
            match operation.status.as_str() {
                "succeeded" => {
                    return operation
                        .analyze_result
                        .ok_or_else(|| Error::Failed("empty result".into()));
                }
                "notStarted" | "running" => {}
                other => {
                    let code = operation.error.map(|e| e.code).filter(|c| !c.is_empty());
                    return Err(Error::Failed(code.unwrap_or_else(|| other.to_owned())));
                }
            }
        }
    }
}

#[async_trait]
impl Analyzer for Client {
    async fn analyze(&self, pdf: &[u8], pages: u32) -> Result<Analysis, Error> {
        let url = format!(
            "{}/documentintelligence/documentModels/prebuilt-layout:analyze?_overload=analyzeDocument&api-version={API_VERSION}&features=keyValuePairs&pages=1-{pages}",
            self.endpoint
        );
        let response = self
            .http
            .post(url)
            .header("Ocp-Apim-Subscription-Key", &self.key)
            .json(&json!({ "base64Source": BASE64_STANDARD.encode(pdf) }))
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(Error::Status(response.status().as_u16()));
        }
        // The key goes with every poll, so only follow an address on the configured resource.
        let location = response
            .headers()
            .get("operation-location")
            .and_then(|v| v.to_str().ok())
            .filter(|l| {
                l.strip_prefix(&self.endpoint)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
            .ok_or(Error::Location)?
            .to_owned();
        tokio::time::timeout(TIMEOUT, self.poll(&location))
            .await
            .map_err(|_| Error::Timeout)?
    }
}

fn retry_after(response: &reqwest::Response) -> Duration {
    let seconds = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    seconds
        .map_or(MIN_POLL, Duration::from_secs)
        .clamp(MIN_POLL, Duration::from_secs(15))
}

async fn read<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, Error> {
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    Ok(response.json().await?)
}
