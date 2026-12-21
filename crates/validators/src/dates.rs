use jiff::civil::Date;

use crate::{Invalid, Rules, Validated, tokens};

pub fn validate(rules: &Rules, input: &str, today: Date) -> Validated {
    let (d, m, y) = parse(input, today)
        .ok_or_else(|| Invalid::new("I need a full date, with the day, month and year."))?;
    let date =
        Date::new(y, m, d).map_err(|_| Invalid::new("That date doesn't exist on the calendar."))?;
    if rules.not_future && date > today {
        return Err(Invalid::new("That date is in the future."));
    }
    let had_birthday = (today.month(), today.day()) >= (date.month(), date.day());
    let age = today.year() - date.year() - i16::from(!had_birthday);
    if rules.min_age.is_some_and(|min| age < min) {
        return Err(Invalid::new("That date is too recent for this question."));
    }
    if rules.max_age.is_some_and(|max| age > max) {
        return Err(Invalid::new("That date is too long ago for this question."));
    }
    Ok(format!("{d:02}/{m:02}/{y:04}"))
}

fn parse(input: &str, today: Date) -> Option<(i8, i8, i16)> {
    let words: Vec<String> = tokens(input)
        .into_iter()
        .filter(|t| !["the", "of", "and", "in"].contains(&t.as_str()))
        .collect();
    let Some(at) = words.iter().position(|w| month(w).is_some()) else {
        let [a, b, c] = &words[..] else { return None };
        // Australian order, unless the year comes first.
        let (d, y) = if a.len() == 4 { (c, a) } else { (a, c) };
        return Some((
            d.parse().ok()?,
            b.parse().ok()?,
            year(std::slice::from_ref(y), today)?,
        ));
    };
    let m = month(&words[at])?;
    let (before, after) = (&words[..at], &words[at + 1..]);
    if before.is_empty() {
        let (d, used) = day(after)?;
        Some((d, m, year(&after[used..], today)?))
    } else {
        let (d, used) = day(before)?;
        (used == before.len()).then_some(())?;
        Some((d, m, year(after, today)?))
    }
}

fn month(word: &str) -> Option<i8> {
    const NAMES: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    if word == "sept" {
        return Some(9);
    }
    let i = NAMES
        .iter()
        .position(|n| *n == word || (word.len() == 3 && n.starts_with(word)))?;
    i8::try_from(i + 1).ok()
}

/// Cardinal or ordinal below one hundred, as a single word.
fn number(word: &str) -> Option<i16> {
    const SMALL: [(&str, &str); 20] = [
        ("zero", "oh"),
        ("one", "first"),
        ("two", "second"),
        ("three", "third"),
        ("four", "fourth"),
        ("five", "fifth"),
        ("six", "sixth"),
        ("seven", "seventh"),
        ("eight", "eighth"),
        ("nine", "ninth"),
        ("ten", "tenth"),
        ("eleven", "eleventh"),
        ("twelve", "twelfth"),
        ("thirteen", "thirteenth"),
        ("fourteen", "fourteenth"),
        ("fifteen", "fifteenth"),
        ("sixteen", "sixteenth"),
        ("seventeen", "seventeenth"),
        ("eighteen", "eighteenth"),
        ("nineteen", "nineteenth"),
    ];
    const TENS: [(&str, &str); 8] = [
        ("twenty", "twentieth"),
        ("thirty", "thirtieth"),
        ("forty", "fortieth"),
        ("fifty", "fiftieth"),
        ("sixty", "sixtieth"),
        ("seventy", "seventieth"),
        ("eighty", "eightieth"),
        ("ninety", "ninetieth"),
    ];
    let find = |list: &[(&str, &str)]| list.iter().position(|(c, o)| *c == word || *o == word);
    if let Some(i) = find(&SMALL) {
        return i16::try_from(i).ok();
    }
    if let Some(i) = find(&TENS) {
        return i16::try_from((i + 2) * 10).ok();
    }
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|s| word.strip_suffix(s))
        .unwrap_or(word);
    digits.parse().ok().filter(|n| *n >= 0)
}

fn is_tens(word: &str) -> bool {
    word.bytes().all(|b| b.is_ascii_alphabetic()) && number(word).is_some_and(|n| n >= 20)
}

fn day(words: &[String]) -> Option<(i8, usize)> {
    let first = number(words.first()?)?;
    if is_tens(&words[0])
        && let Some(unit) = words.get(1).and_then(|w| number(w)).filter(|n| (1..10).contains(n))
        // "March twenty, two thousand": the "two" belongs to the year.
        && words.get(2).is_none_or(|w| w != "thousand")
    {
        return Some((i8::try_from(first + unit).ok()?, 2));
    }
    Some((i8::try_from(first).ok()?, 1))
}

fn year(words: &[String], today: Date) -> Option<i16> {
    if let [w] = words
        && w.len() == 4
        && let Ok(y) = w.parse()
    {
        return Some(y);
    }
    for (scale, value) in [("thousand", 1000), ("hundred", 100)] {
        if let Some(i) = words.iter().position(|w| w == scale) {
            let [lead] = groups(&words[..i])?[..] else {
                return None;
            };
            let rest = match groups(&words[i + 1..])?[..] {
                [] => 0,
                [n] => n,
                _ => return None,
            };
            return Some(lead * value + rest);
        }
    }
    match groups(words)?[..] {
        [century @ 18..=20, rest] if rest >= 10 => Some(century * 100 + rest),
        [century @ 18..=20, 0, unit @ 0..=9] => Some(century * 100 + unit),
        [short @ 0..=99] => {
            let this_century = 2000 + short;
            Some(if this_century > today.year() {
                this_century - 100
            } else {
                this_century
            })
        }
        _ => None,
    }
}

/// Splits spoken numbers into values below one hundred: "nineteen eighty five" gives 19, 85.
fn groups(words: &[String]) -> Option<Vec<i16>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut n = number(&words[i]).filter(|n| *n < 100)?;
        if is_tens(&words[i])
            && let Some(unit) = words
                .get(i + 1)
                .and_then(|w| number(w))
                .filter(|n| (1..10).contains(n))
        {
            n += unit;
            i += 1;
        }
        out.push(n);
        i += 1;
    }
    Some(out)
}
