//! Pure validation and normalisation of spoken or typed answers.

mod dates;
mod digits;
mod words;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    #[default]
    Text,
    Date,
    /// A month and year, such as when a card runs out.
    Expiry,
    Email,
    Phone,
    Postcode,
    Medicare,
    MedicareIrn,
    State,
    YesNo,
    Choice,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub not_future: bool,
    pub min_age: Option<i16>,
    pub max_age: Option<i16>,
    pub max_length: Option<usize>,
    /// Filled from the field's options just before validating.
    #[serde(skip)]
    pub options: Vec<String>,
}

/// A short reason the agent can say aloud. It never repeats the user's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Invalid {
    pub reason: String,
}

impl Invalid {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

pub type Validated = Result<String, Invalid>;

const DEFAULT_MAX_LENGTH: usize = 500;

/// Validates `input` and returns its normalised form. `today` is passed in to keep this pure.
pub fn validate(kind: FieldType, rules: &Rules, input: &str, today: Date) -> Validated {
    // Control characters and text-direction marks can't be seen, so they never belong in an answer.
    let input: String = input
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{200b}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'))
        .collect();
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if input.is_empty() {
        return Err(Invalid::new("I didn't get an answer for that."));
    }
    // Spoken numbers are much longer than what goes on the form, so the limit is for text only.
    let limit = rules.max_length.filter(|_| kind == FieldType::Text);
    let room = limit.unwrap_or(DEFAULT_MAX_LENGTH);
    // "0412 345 678" fits a ten-character box once the spaces are gone.
    let digits = input.bytes().all(|b| b.is_ascii_digit() || b == b' ');
    let input = if digits && input.len() > room {
        input.replace(' ', "")
    } else {
        input
    };
    let input = within(input, Some(room))?;
    match kind {
        FieldType::Text => Ok(input),
        FieldType::Date => dates::validate(rules, &input, today),
        FieldType::Expiry => dates::month_year(rules, &input, today),
        // Unlike the spaces in a number, no part of an address can be dropped to make it fit.
        FieldType::Email => words::email(&input).and_then(|e| within(e, rules.max_length)),
        FieldType::Phone => digits::phone(&input),
        FieldType::Postcode => digits::postcode(&input),
        FieldType::Medicare => digits::medicare(&input),
        FieldType::MedicareIrn => digits::irn(&input),
        FieldType::State => words::state(&input),
        FieldType::YesNo => words::yes_no(&input),
        FieldType::Choice => words::choice(&rules.options, &input),
    }
}

fn within(answer: String, room: Option<usize>) -> Validated {
    match room {
        Some(room) if answer.chars().count() > room => Err(Invalid::new(format!(
            "The form only has room for {room} characters there."
        ))),
        _ => Ok(answer),
    }
}

fn tokens(input: &str) -> Vec<String> {
    input
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect()
}
