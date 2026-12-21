//! The form schema shared by every part of FormTalk, and how it is built from a PDF.

pub mod acroform;
pub mod geometry;
mod layout;
mod tidy;

use lopdf::Document;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub use validators::{FieldType, Rules};

pub use layout::{merge, unlabelled};
pub use tidy::{Gemini, TextModel, tidy};

/// Limits how far a small upload can expand in memory.
const MAX_PAGE_TEXT: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("That file isn't a PDF I can read.")]
    Unreadable,
    #[error("That PDF is password protected.")]
    Encrypted,
    #[error("That PDF has {0} pages. The limit is {1}.")]
    TooManyPages(usize, usize),
    #[error("the text model failed: {0}")]
    Model(String),
}

/// `[x0, y0, x1, y1]` in PDF points, from the bottom left of the unrotated page.
pub type Rect = [f32; 4];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub form_id: Uuid,
    pub title: String,
    pub sections: Vec<Section>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub question: String,
    pub section: String,
    #[serde(rename = "type")]
    pub kind: FieldType,
    pub required: bool,
    pub options: Option<Vec<String>>,
    pub validation: Rules,
    pub source: Source,
    pub acroform_name: Option<String>,
    pub page: u32,
    pub bbox: Rect,
    /// Where to tick for each option.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<TickBox>,
    pub value: Option<String>,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickBox {
    pub option: String,
    pub bbox: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Acroform,
    Layout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Empty,
    Answered,
    Invalid,
    Skipped,
    Confirmed,
}

/// Opens an upload and checks it is something we can fill in.
pub fn open(pdf: &[u8], max_pages: usize) -> Result<Document, Error> {
    if !pdf.starts_with(b"%PDF-") {
        return Err(Error::Unreadable);
    }
    let doc = Document::load_mem(pdf).map_err(|_| Error::Unreadable)?;
    if doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err(Error::Encrypted);
    }
    match doc.get_pages().len() {
        0 => Err(Error::Unreadable),
        n if n > max_pages => Err(Error::TooManyPages(n, max_pages)),
        _ => Ok(doc),
    }
}

/// Whether the end of the file is missing. The reader repairs what it can and drops the rest.
pub fn cut_off(pdf: &[u8]) -> bool {
    !pdf.windows(5).any(|w| w == b"%%EOF")
}

/// The form as the PDF itself describes it. Flat and scanned PDFs have no fields yet.
pub fn read(doc: &Document) -> Form {
    acroform::form(doc)
}

/// Text of each page, for guidance lookup. Scanned pages come back empty.
pub fn page_text(doc: &Document) -> Vec<(u32, String)> {
    doc.get_pages()
        .into_keys()
        .map(|n| {
            let chunks = doc.extract_text_chunks_with_limit(&[n], MAX_PAGE_TEXT);
            (n, chunks.into_iter().flatten().collect::<String>())
        })
        .collect()
}

/// Guesses a type from a label. The text model may refine it later.
fn infer(label: &str) -> (FieldType, Rules) {
    // Field names often run together, as in "MobileNumber" and "Email1".
    let mut spread = String::new();
    let mut last = ' ';
    for c in label.chars() {
        if last.is_lowercase() && c.is_uppercase() {
            spread.push(' ');
        }
        spread.push(c);
        last = c;
    }
    let lower = format!("{label} {spread}").to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    let numbered = |w: &str| {
        words
            .iter()
            .any(|x| x.trim_end_matches(|c: char| c.is_ascii_digit()) == w)
    };
    // "City, state and postcode" is one box for several things.
    let place = [
        has("city") || has("suburb") || has("town"),
        has("state"),
        has("postcode") || has("zip"),
    ];
    let kind = if has("irn") || (has("medicare") && has("reference")) {
        FieldType::MedicareIrn
    } else if has("medicare") {
        FieldType::Medicare
    } else if numbered("email") || lower.contains("e-mail") {
        FieldType::Email
    } else if numbered("phone") || numbered("mobile") || numbered("telephone") {
        FieldType::Phone
    } else if place.into_iter().filter(|p| *p).count() > 1 {
        FieldType::Text
    } else if has("postcode") {
        FieldType::Postcode
    } else if has("expiry") || has("expires") || (has("valid") && (has("to") || has("until"))) {
        FieldType::Expiry
    } else if has("date") || has("dob") || has("birth") {
        FieldType::Date
    } else if has("state") {
        FieldType::State
    } else {
        FieldType::Text
    };
    // Our phone, state and postcode checks are for Australian answers.
    let abroad = has("overseas") || lower.contains("outside australia");
    let kind = match kind {
        FieldType::Phone | FieldType::State | FieldType::Postcode if abroad => FieldType::Text,
        _ => kind,
    };
    (kind, rules_for(kind, label))
}

/// Whether a box is big enough for a whole answer. Some forms split dates and
/// phone numbers over several small boxes.
fn fits(kind: FieldType, room: usize) -> bool {
    room >= match kind {
        FieldType::Medicare | FieldType::Phone => 10,
        FieldType::Date => 8,
        FieldType::Expiry => 6,
        FieldType::Email => 6,
        FieldType::Postcode => 4,
        FieldType::State => 3,
        _ => 0,
    }
}

fn rules_for(kind: FieldType, label: &str) -> Rules {
    let lower = label.to_lowercase();
    if kind == FieldType::Date && (lower.contains("birth") || lower.contains("dob")) {
        return Rules {
            not_future: true,
            min_age: Some(0),
            max_age: Some(120),
            ..Rules::default()
        };
    }
    Rules::default()
}

fn question(label: &str, kind: FieldType) -> String {
    match kind {
        FieldType::YesNo => format!("{label}: yes or no?"),
        _ => format!("What should I put for {label}?"),
    }
}

fn slug(text: &str) -> String {
    let parts: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let joined: String = parts.join("_").chars().take(48).collect();
    if joined.is_empty() {
        "field".into()
    } else {
        joined
    }
}

fn unique_id(base: &str, taken: &[Field]) -> String {
    let base = slug(base);
    let free = |id: &str| taken.iter().all(|f| f.id != id);
    if free(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|id| free(id))
        .unwrap_or(base)
}

/// Strips the markers forms use for required fields. Returns whether one was present.
fn clean_label(raw: &str) -> (String, bool) {
    let required = raw.contains('*') || raw.to_lowercase().contains("(required)");
    let text = raw
        .replace(['*', '_'], " ")
        .replace("(required)", "")
        .replace("(Required)", "");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (text.trim_end_matches([':', '.', ' ']).to_owned(), required)
}
