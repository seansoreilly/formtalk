use crate::{Invalid, Validated, tokens};

pub fn email(input: &str) -> Validated {
    let joined: String = input
        .to_lowercase()
        .split(' ')
        .map(|w| match w {
            "at" => "@",
            "dot" => ".",
            "underscore" => "_",
            "dash" | "hyphen" => "-",
            "plus" => "+",
            other => other,
        })
        .collect();
    let labels_ok = |s: &str| s.split('.').all(|l| !l.is_empty());
    let valid = joined.split_once('@').is_some_and(|(local, domain)| {
        labels_ok(local)
            && labels_ok(domain)
            && domain.contains('.')
            && local
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._%+-'".contains(c))
            && domain
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    });
    if valid {
        Ok(joined)
    } else {
        Err(Invalid::new(
            "That doesn't look like a complete email address.",
        ))
    }
}

pub fn state(input: &str) -> Validated {
    state_code(input)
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
        "tas" | "tasmania" => "TAS",
        "act" | "a c t" | "australian capital territory" => "ACT",
        "nt" | "n t" | "northern territory" => "NT",
        _ => return None,
    };
    Some(code)
}

pub fn yes_no(input: &str) -> Validated {
    let words = tokens(input);
    let any = |set: &[&str]| words.iter().any(|w| set.contains(&w.as_str()));
    let yes = any(&["yes", "yep", "yeah", "y", "true", "correct"]);
    let no = any(&["no", "nope", "nah", "n", "false", "not"]);
    match (yes, no) {
        (true, false) => Ok("Yes".into()),
        (false, true) => Ok("No".into()),
        _ => Err(Invalid::new("I need a yes or a no for that one.")),
    }
}

pub fn choice(options: &[String], input: &str) -> Validated {
    let said = tokens(input);
    let phrase = said.join(" ");
    let normal = |o: &String| tokens(o).join(" ");
    if let Some(o) = options.iter().find(|o| normal(o) == phrase) {
        return Ok(o.clone());
    }
    // Lists often hold "NSW" when people say "New South Wales", or the reverse.
    if let Some(code) = state_code(input)
        && let Some(o) = options.iter().find(|o| state_code(o) == Some(code))
    {
        return Ok(o.clone());
    }
    let negated = said
        .iter()
        .any(|w| ["not", "no", "never", "isn"].contains(&w.as_str()));
    if !negated {
        let contained: Vec<_> = options
            .iter()
            .filter(|o| {
                let o = tokens(o);
                !o.is_empty() && said.windows(o.len()).any(|w| w == o)
            })
            .collect();
        if let [only] = contained[..] {
            return Ok(only.clone());
        }
        if contained.is_empty() {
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
