use crate::{Invalid, Validated, tokens, words::state_code};

/// A single digit as people say it.
pub fn digit(word: &str) -> Option<&'static str> {
    Some(match word {
        "zero" | "oh" | "o" => "0",
        "one" => "1",
        "two" => "2",
        "three" => "3",
        "four" => "4",
        "five" => "5",
        "six" => "6",
        "seven" => "7",
        "eight" => "8",
        "nine" => "9",
        _ => return None,
    })
}

fn without_thanks(input: &str) -> Vec<String> {
    let mut said = tokens(input);
    while said
        .last()
        .is_some_and(|w| ["please", "thanks", "thank", "you"].contains(&w.as_str()))
    {
        said.pop();
    }
    said
}

/// Reads digits written or spoken one at a time, including "double" and "triple".
fn read(input: &str) -> Option<String> {
    let mut out = String::new();
    let mut repeat = 1;
    const LEAD: [&str; 14] = [
        "my", "the", "it", "its", "s", "is", "phone", "mobile", "number", "medicare", "card",
        "postcode", "irn", "plus",
    ];
    let said = without_thanks(input);
    for token in said.into_iter().skip_while(|t| LEAD.contains(&t.as_str())) {
        let part = match token.as_str() {
            "double" => {
                repeat = 2;
                continue;
            }
            "triple" => {
                repeat = 3;
                continue;
            }
            t if digit(t).is_some() => digit(t)?,
            t if t.bytes().all(|b| b.is_ascii_digit()) => t,
            _ => return None,
        };
        if repeat > 1 && part.len() != 1 {
            return None;
        }
        out.push_str(&part.repeat(repeat));
        repeat = 1;
    }
    (repeat == 1 && !out.is_empty()).then_some(out)
}

pub fn phone(input: &str) -> Validated {
    let bad = || {
        Invalid::new(
            "That doesn't look like an Australian phone number. Give all the digits, with the area code for a landline.",
        )
    };
    let mut d = read(input).ok_or_else(bad)?;
    let heard = |count: usize| {
        Invalid::new(format!(
            "I heard {count} digits. An Australian number has 10, with the area code for a landline. For a number overseas, start with plus and the country code."
        ))
    };
    // Overseas forms: +61, 0061, and +61 (0).
    let local = d.strip_prefix("0061").or_else(|| d.strip_prefix("61"));
    if let Some(rest) = local.map(|r| r.strip_prefix('0').unwrap_or(r))
        && rest.len() == 9
    {
        d = format!("0{rest}");
    }
    if d.len() == 6 && d.starts_with("13") {
        return Ok(format!("{} {} {}", &d[..2], &d[2..4], &d[4..]));
    }
    // Overseas numbers are kept as said, after the country code's plus.
    let abroad = input.trim_start().starts_with('+') || d.starts_with("00");
    if abroad && d.len() != 10 {
        let digits = d.trim_start_matches("00");
        return match digits.len() {
            8..=15 => Ok(format!("+{digits}")),
            n => Err(heard(n)),
        };
    }
    if d.len() != 10 {
        return Err(heard(d.len()));
    }
    if d.starts_with("1300") || d.starts_with("1800") {
        return Ok(format!("{} {} {}", &d[..4], &d[4..7], &d[7..]));
    }
    match &d[..2] {
        "04" => Ok(format!("{} {} {}", &d[..4], &d[4..7], &d[7..])),
        "02" | "03" | "07" | "08" => Ok(format!("({}) {} {}", &d[..2], &d[2..6], &d[6..])),
        _ => Err(bad()),
    }
}

pub fn postcode(input: &str) -> Validated {
    let mut said = without_thanks(input);
    // "NSW 2000" and "Victoria 3000".
    for n in (1..=3).rev() {
        if said.len() > n && state_code(&said[..n].join(" ")).is_some() {
            said.drain(..n);
        }
    }
    let input = said.join(" ");
    // "Two thousand" and "oh eight hundred" are how people say 2000 and 0800.
    let round = |word: &str, zeros: &str| Some(read(input.strip_suffix(word)?)? + zeros);
    round(" thousand", "000")
        .or_else(|| round(" hundred", "00"))
        .or_else(|| read(&input))
        .filter(|d| d.len() == 4 && d.as_str() >= "0200")
        .ok_or_else(|| Invalid::new("A postcode has four digits."))
}

pub fn medicare(input: &str) -> Validated {
    let d = read(input);
    if d.as_ref().is_some_and(|d| d.len() == 11) {
        return Err(Invalid::new(
            "I only need the first ten digits. The last one is your I R N, which is separate.",
        ));
    }
    let d = d
        .filter(|d| d.len() == 10)
        .ok_or_else(|| Invalid::new("A Medicare card number has ten digits."))?;
    let n: Vec<u32> = d.bytes().map(|b| u32::from(b - b'0')).collect();
    let sum: u32 = n
        .iter()
        .zip([1, 3, 7, 9, 1, 3, 7, 9])
        .map(|(a, w)| a * w)
        .sum();
    if !(2..=6).contains(&n[0]) || sum % 10 != n[8] || n[9] == 0 {
        return Err(Invalid::new(
            "That Medicare number doesn't check out. One of the digits may be wrong.",
        ));
    }
    Ok(format!("{} {} {}", &d[..4], &d[4..9], &d[9..]))
}

pub fn irn(input: &str) -> Validated {
    read(input)
        .filter(|d| d.len() == 1 && d != "0")
        .ok_or_else(|| {
            Invalid::new(
                "The I R N is the single digit, one to nine, next to your name on the card.",
            )
        })
}
