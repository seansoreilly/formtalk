use crate::{Invalid, Validated, digits::digit, tokens};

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
    const LEADS: [&str; 12] = [
        "my email address is",
        "my email is",
        "the email is",
        "email is",
        "it is",
        "it's",
        "its",
        "sure",
        "okay",
        "ok",
        "yes",
        "um",
    ];
    while let Some(lead) = LEADS.iter().find_map(|lead| {
        let lead: Vec<&str> = lead.split(' ').collect();
        // "Sure at example dot com" really is an address.
        let after = words.get(lead.len())?;
        (words.starts_with(&lead) && !matches!(*after, "at" | "dot" | "@")).then_some(lead.len())
    }) {
        words.drain(..lead);
    }
    for tail in [
        "all lowercase",
        "all lower case",
        "lowercase",
        "that's all",
        "thats all",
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
            // "Jane one two" is jane12. A number word on its own could be a name, and "o" is a letter.
            (word, _)
                if word.len() > 2
                    && !joined.contains('@')
                    && joined.ends_with(|c: char| c.is_ascii_alphanumeric()) =>
            {
                (digit(word).unwrap_or(word), 1)
            }
            (word, _) => (word, 1),
        };
        i += used;
        let is_symbol = |c: char| "@._-+".contains(c);
        // Single letters and numbers are spelling. Two whole words in a row are not.
        let spelled = part.chars().count() == 1 || part.bytes().all(|b| b.is_ascii_digit());
        if after_word && !part.starts_with(is_symbol) && !spelled {
            return Err(bad());
        }
        joined.push_str(part);
        after_word = !part.ends_with(is_symbol) && !spelled;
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

pub fn state_code(input: &str) -> Option<&'static str> {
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

/// The words of an answer with a space at each end, so phrases can be found whole.
fn spaced(input: &str) -> String {
    let plain = input.replace(['\'', '\u{2019}'], "");
    format!(" {} ", tokens(&plain).join(" "))
}

fn any(said: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| said.contains(&format!(" {p} ")))
}

fn unsure(said: &str) -> bool {
    any(
        said,
        &[
            "not sure",
            "unsure",
            "dont know",
            "do not know",
            "not certain",
            "no idea",
            "no clue",
            "dunno",
        ],
    )
}

fn not_applicable(said: &str) -> bool {
    any(
        said,
        &["n a", "na", "not applicable", "not apply", "doesnt apply"],
    )
}

pub fn yes_no(input: &str) -> Validated {
    let unclear = || Invalid::new("I need a yes or a no for that one.");
    let mut said = spaced(input);
    // Whether "I have no worries" means yes depends on the question.
    if unsure(&said)
        || not_applicable(&said)
        || any(
            &said,
            &[
                "maybe",
                "dont mind",
                "do not mind",
                "have no worries",
                "have no problems",
                "no doubt",
                "say no",
            ],
        )
    {
        return Err(unclear());
    }
    for polite in ["no problem", "no worries"] {
        said = said.replace(&format!(" {polite} "), " ");
    }
    let any = |phrases: &[&str]| any(&said, phrases);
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
    // Trouble with the conversation, or not wanting to say, isn't a no.
    if !yes
        && any(&[
            "understand",
            "catch",
            "hear",
            "repeat",
            "cant say",
            "not to say",
            "rather not",
        ])
        // "No, not that I recall" is still a no.
        || !yes && !no && any(&["recall", "remember"])
    {
        return Err(unclear());
    }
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
    let refuse = || {
        Err(Invalid::new(format!(
            "Please choose one of these: {}.",
            options.join(", ")
        )))
    };
    let said = tokens(input);
    let phrase = said.join(" ");
    let normal = |o: &String| tokens(o).join(" ");
    if let Some(o) = options.iter().find(|o| normal(o) == phrase) {
        return Ok(o.clone());
    }
    // "In active" and "un employed" are how speech arrives for words that reverse the meaning.
    let run_on = said.concat();
    // "I'm mobile" is not "immobile", and without the apostrophe there is no telling.
    let contracted = input.contains(['\'', '\u{2019}']);
    if !contracted
        && said.first().is_none_or(|w| w != "im")
        && let Some(o) = only(options, |o| tokens(o).concat() == run_on)
    {
        return Ok(o.clone());
    }
    let starts = |o: &String, words: &[&str]| {
        tokens(o)
            .first()
            .is_some_and(|first| words.contains(&first.as_str()))
    };
    // A yes or no question, whatever words are used for the answer.
    if let Some(yes) = only(options, |o| starts(o, &["yes", "y"]))
        && let Some(no) = only(options, |o| starts(o, &["no", "n"]))
    {
        let said = spaced(input);
        // "Yes, sometimes" isn't a plain yes when "Sometimes" is on the list.
        let another = options
            .iter()
            .any(|o| o != yes && o != no && said.contains(&spaced(o)));
        if !another && let Ok(answer) = yes_no(input) {
            return Ok(if answer == "Yes" { yes } else { no }.clone());
        }
        for meaning in [unsure, not_applicable] {
            if meaning(&said)
                && !starts(&phrase, &["yes", "yeah"])
                && let Some(o) = only(options, |o| meaning(&spaced(o)))
            {
                return Ok(o.clone());
            }
        }
    }
    // Lists often hold "NSW" when people say "New South Wales", or the reverse.
    if let Some(code) = state_in(input)
        && let Some(o) = options.iter().find(|o| state_code(o) == Some(code))
    {
        return Ok(o.clone());
    }
    // A word that is itself an answer here can't be ignored: "yes no", "one two".
    let yes_matters = options.iter().any(|o| starts(o, &["yes", "y", "no", "n"]));
    let ignored = |w: &String| {
        is_filler(w)
            && !(yes_matters && matches!(w.as_str(), "yes" | "yeah"))
            && options.iter().all(|o| normal(o) != *w)
    };
    // Any other word could change the meaning: "I haven't got a car", "self employed".
    let contained = |o: &String| {
        let o = tokens(o);
        !o.is_empty()
            && (0..=said.len().saturating_sub(o.len())).any(|at| {
                said[at..].starts_with(&o)
                    && said[..at].iter().chain(&said[at + o.len()..]).all(ignored)
            })
    };
    if let Some(found) = only(options, contained) {
        // "Ill legal" is nearly "illegal", so don't settle for "legal".
        let doubtful = options.iter().any(|o| {
            let o = tokens(o).concat();
            let slip = o.len() != run_on.len() && distance(&o, &run_on) <= 1;
            o.len() >= 6 && o != tokens(found).concat() && (slip || (o == run_on && !contracted))
        });
        return if doubtful {
            refuse()
        } else {
            Ok(found.clone())
        };
    }
    if options.iter().any(contained) || said.iter().all(|w| is_filler(w)) {
        return refuse();
    }
    // Forgives a slip in spelling, but never in a number.
    let numbers = |words: Vec<String>| {
        words
            .into_iter()
            .filter(|w| w.contains(|c: char| c.is_ascii_digit()))
            .collect::<Vec<_>>()
    };
    let mut near: Vec<_> = options
        .iter()
        .filter(|o| numbers(tokens(o)) == numbers(said.clone()))
        .map(|o| (distance(&normal(o), &phrase), o))
        .filter(|(d, o)| *d * 5 <= normal(o).chars().count())
        .collect();
    near.sort_by_key(|(d, _)| *d);
    match near[..] {
        [(_, only)] => Ok(only.clone()),
        [(a, best), (b, _), ..] if a < b => Ok(best.clone()),
        _ => refuse(),
    }
}

/// The one option that passes, or nothing if several do.
fn only(options: &[String], passes: impl Fn(&String) -> bool) -> Option<&String> {
    let mut found = options.iter().filter(|o| passes(o));
    found.next().filter(|_| found.next().is_none())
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
