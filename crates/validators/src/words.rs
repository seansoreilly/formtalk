use crate::{Invalid, Validated, tokens};

/// Reads a typed or spoken address. Words are never run together, because
/// "my email is jane at..." would become part of the address.
pub fn email(input: &str) -> Validated {
    let bad = || {
        Invalid::new(
            "I need the email address on its own, such as jane dot citizen at example dot com.",
        )
    };
    let lower = input.to_lowercase().replace('\u{2019}', "'");
    let mut words: Vec<&str> = lower
        .split(' ')
        .map(|w| w.trim_matches(|c: char| ",;:!?\"()<>".contains(c)))
        .map(|w| w.strip_suffix('.').filter(|w| !w.is_empty()).unwrap_or(w))
        .filter(|w| !w.is_empty())
        .collect();
    let typed: Vec<&str> = words.iter().copied().filter(|w| w.contains('@')).collect();
    if let [address] = typed[..]
        && is_address(address)
    {
        return Ok(address.to_owned());
    }
    for lead in [
        "my email address is",
        "my email is",
        "the email is",
        "email is",
    ] {
        let lead: Vec<&str> = lead.split(' ').collect();
        if words.starts_with(&lead) {
            words.drain(..lead.len());
            break;
        }
    }
    for tail in [
        "all lowercase",
        "all lower case",
        "lowercase",
        "thanks",
        "thank you",
        "please",
    ] {
        let tail: Vec<&str> = tail.split(' ').collect();
        if words.ends_with(&tail) {
            words.truncate(words.len() - tail.len());
        }
    }
    let mut joined = String::new();
    let mut after_word = false;
    let mut i = 0;
    while i < words.len() {
        let pair = words.get(i + 1).map(|next| (words[i], *next));
        let (part, used) = match (words[i], pair) {
            (_, Some(("at", "sign"))) => ("@", 2),
            (_, Some(("full", "stop"))) => (".", 2),
            ("at", _) => ("@", 1),
            ("dot" | "period", _) => (".", 1),
            ("underscore", _) => ("_", 1),
            ("dash" | "hyphen", _) => ("-", 1),
            ("plus", _) => ("+", 1),
            (word, _) => (word, 1),
        };
        i += used;
        let symbol = part.chars().all(|c| "@._-+".contains(c));
        // Single letters and numbers are spelling. Two whole words in a row are not.
        let spelled = part.chars().count() == 1 || part.bytes().all(|b| b.is_ascii_digit());
        if after_word && !symbol && !spelled {
            return Err(bad());
        }
        joined.push_str(part);
        after_word = !symbol && !spelled;
    }
    if is_address(&joined) {
        Ok(joined)
    } else {
        Err(bad())
    }
}

fn is_address(text: &str) -> bool {
    let labels_ok = |s: &str| s.split('.').all(|l| !l.is_empty());
    text.split_once('@').is_some_and(|(local, domain)| {
        labels_ok(local)
            && labels_ok(domain)
            && domain.contains('.')
            && local
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._%+-'".contains(c))
            && domain
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    })
}

/// Words that can surround an answer without changing its meaning.
const FILLER: [&str; 50] = [
    "i",
    "im",
    "ive",
    "id",
    "ill",
    "am",
    "is",
    "its",
    "it",
    "s",
    "m",
    "d",
    "a",
    "an",
    "the",
    "my",
    "me",
    "that",
    "thats",
    "one",
    "would",
    "like",
    "want",
    "to",
    "choose",
    "pick",
    "say",
    "take",
    "have",
    "got",
    "by",
    "live",
    "in",
    "from",
    "at",
    "with",
    "for",
    "please",
    "thanks",
    "thank",
    "you",
    "yes",
    "yeah",
    "um",
    "uh",
    "just",
    "go",
    "ll",
    "ve",
    "australia",
];

fn is_filler(word: &str) -> bool {
    FILLER.contains(&word)
}

pub fn state(input: &str) -> Validated {
    state_in(input)
        .map(String::from)
        .ok_or_else(|| Invalid::new("I need an Australian state or territory."))
}

fn state_code(input: &str) -> Option<&'static str> {
    let code = match tokens(input).join(" ").as_str() {
        "nsw" | "n s w" | "new south wales" => "NSW",
        "vic" | "victoria" => "VIC",
        "qld" | "queensland" => "QLD",
        "sa" | "s a" | "south australia" => "SA",
        "wa" | "w a" | "western australia" => "WA",
        "tas" | "tasmania" | "tassie" => "TAS",
        "act" | "a c t" | "australian capital territory" => "ACT",
        "nt" | "n t" | "northern territory" => "NT",
        _ => return None,
    };
    Some(code)
}

/// A state on its own or inside a short sentence, such as "I live in Victoria".
fn state_in(input: &str) -> Option<&'static str> {
    state_code(input).or_else(|| {
        let words = tokens(input);
        let first = words.iter().position(|w| !is_filler(w))?;
        let last = words.iter().rposition(|w| !is_filler(w))?;
        // "Australia" is also the end of two state names.
        (last..words.len()).find_map(|end| state_code(&words[first..=end].join(" ")))
    })
}

pub fn yes_no(input: &str) -> Validated {
    let unclear = || Invalid::new("I need a yes or a no for that one.");
    let plain = input.replace(['\'', '\u{2019}'], "");
    let mut said = format!(" {} ", tokens(&plain).join(" "));
    for polite in ["no problem", "no worries"] {
        said = said.replace(&format!(" {polite} "), " ");
    }
    let has = |phrase: &str| said.contains(&format!(" {phrase} "));
    let any = |phrases: &[&str]| phrases.iter().any(|p| has(p));
    if any(&[
        "not sure",
        "unsure",
        "dont know",
        "do not know",
        "not certain",
        "no idea",
        "no clue",
        "maybe",
        "dont mind",
        "do not mind",
    ]) {
        return Err(unclear());
    }
    let mut no = any(&["no", "nope", "nah", "n", "false", "never", "negative"]);
    let negated = any(&["not"]) || said.split(' ').any(is_contraction);
    // "I don't" is a no. "I don't have the card here" is not an answer.
    let short = said.split_whitespace().count() <= 4;
    let yes = any(&[
        "yes",
        "yep",
        "yeah",
        "yup",
        "y",
        "true",
        "correct",
        "affirmative",
    ]) || (!negated
        && !no
        && short
        && any(&[
            "sure",
            "absolutely",
            "definitely",
            "certainly",
            "of course",
            "ok",
            "okay",
            "i do",
            "i did",
            "i have",
            "i am",
            "thats right",
        ]));
    no |= negated && short && !yes;
    match (yes, no || negated) {
        (true, false) => Ok("Yes".into()),
        (false, _) if no => Ok("No".into()),
        _ => Err(unclear()),
    }
}

fn is_contraction(word: &str) -> bool {
    [
        "dont", "doesnt", "didnt", "havent", "hasnt", "hadnt", "isnt", "arent", "wasnt", "werent",
        "wont", "cant", "wouldnt", "couldnt", "shouldnt",
    ]
    .contains(&word)
}

pub fn choice(options: &[String], input: &str) -> Validated {
    let said = tokens(input);
    let phrase = said.join(" ");
    let normal = |o: &String| tokens(o).join(" ");
    if let Some(o) = options.iter().find(|o| normal(o) == phrase) {
        return Ok(o.clone());
    }
    // A plain yes or no question, whatever words are used for the answer.
    if options.len() == 2
        && let Ok(answer) = yes_no(input)
        && ["yes", "no"]
            .iter()
            .all(|w| options.iter().any(|o| normal(o) == *w))
    {
        let answer = answer.to_lowercase();
        return options
            .iter()
            .find(|o| normal(o) == answer)
            .cloned()
            .ok_or_else(|| Invalid::new("I need a yes or a no for that one."));
    }
    // Lists often hold "NSW" when people say "New South Wales", or the reverse.
    if let Some(code) = state_in(input)
        && let Some(o) = options.iter().find(|o| state_code(o) == Some(code))
    {
        return Ok(o.clone());
    }
    // Any other word could change the meaning: "I haven't got a car", "self employed".
    let first = said.iter().position(|w| !is_filler(w));
    let contained: Vec<_> = options
        .iter()
        .filter(|o| {
            let o = tokens(o);
            !o.is_empty()
                && (0..=said.len().saturating_sub(o.len())).any(|at| {
                    said[at..].starts_with(&o)
                        && said[..at]
                            .iter()
                            .chain(&said[at + o.len()..])
                            .all(|w| is_filler(w))
                })
        })
        .collect();
    if let [only] = contained[..] {
        return Ok(only.clone());
    }
    if contained.is_empty() && first.is_some() {
        let mut near: Vec<_> = options
            .iter()
            .map(|o| (distance(&normal(o), &phrase), o))
            .filter(|(d, o)| *d * 5 <= normal(o).chars().count())
            .collect();
        near.sort_by_key(|(d, _)| *d);
        match near[..] {
            [(_, only)] => return Ok(only.clone()),
            [(a, best), (b, _), ..] if a < b => return Ok(best.clone()),
            _ => {}
        }
    }
    Err(Invalid::new(format!(
        "Please choose one of these: {}.",
        options.join(", ")
    )))
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = substitute.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}
