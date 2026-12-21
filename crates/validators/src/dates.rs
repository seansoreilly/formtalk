use jiff::civil::Date;

use crate::{Invalid, Rules, Validated, tokens};

pub fn validate(rules: &Rules, input: &str, today: Date) -> Validated {
    let (d, m, y) = parse(input, rules, today).ok_or_else(|| {
        Invalid::new("I need a full date, with the day, the month and all four digits of the year.")
    })?;
    let date = Date::new(y, m, d).map_err(|_| {
        // "12/25/1985" is how Americans write Christmas.
        Invalid::new(if m > 12 && d <= 12 {
            "Dates here are day first, then the month, such as 25/12/1985."
        } else {
            "That date doesn't exist on the calendar."
        })
    })?;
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

/// A month and year, written as 05/2030.
pub fn month_year(rules: &Rules, input: &str, today: Date) -> Validated {
    let bad =
        || Invalid::new("I need the month and all four digits of the year, such as May 2030.");
    let words: Vec<String> = tokens(input)
        .into_iter()
        .filter(|t| !FILLER.contains(&t.as_str()))
        .collect();
    let (first, rest) = words.split_first().ok_or_else(bad)?;
    let m = match month(first) {
        Some(m) => m,
        // Only a number of one or two digits is a month. "2030" alone has none.
        None if first.len() <= 2 => first.parse().map_err(|_| bad())?,
        None => return Err(bad()),
    };
    if !(1..=12).contains(&m) {
        return Err(Invalid::new("A month is a number from 1 to 12."));
    }
    // On a card, "27" can only mean 2027.
    let short = match rest {
        [w] if w.len() == 2 => w.parse::<i16>().ok().map(|n| 2000 + n),
        _ => None,
    };
    let y = short.or_else(|| year(rest, rules, today)).ok_or_else(bad)?;
    Ok(format!("{m:02}/{y:04}"))
}

/// Words people put around a date.
const FILLER: [&str; 37] = [
    "the",
    "of",
    "and",
    "in",
    "i",
    "was",
    "born",
    "on",
    "it",
    "its",
    "s",
    "is",
    "my",
    "birthday",
    "date",
    "birth",
    "dob",
    "please",
    "thanks",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "tues",
    "wed",
    "weds",
    "thu",
    "thur",
    "thurs",
    "fri",
    "sat",
    "sun",
];

fn parse(input: &str, rules: &Rules, today: Date) -> Option<(i8, i8, i16)> {
    let words: Vec<String> = tokens(input)
        .into_iter()
        .filter(|t| !FILLER.contains(&t.as_str()))
        .collect();
    let Some(at) = words.iter().position(|w| month(w).is_some()) else {
        // Australian order, unless the year comes first.
        if let [y, m, d] = &words[..]
            && y.len() == 4
            && y.bytes().all(|b| b.is_ascii_digit())
        {
            let year = year(std::slice::from_ref(y), rules, today)?;
            return Some((d.parse().ok()?, m.parse().ok()?, year));
        }
        let (d, used) = day(&words)?;
        let (m, more) = day(&words[used..])?;
        return Some((d, m, year(&words[used + more..], rules, today)?));
    };
    let m = month(&words[at])?;
    let (before, after) = (&words[..at], &words[at + 1..]);
    if before.is_empty() {
        // "March nineteen eighty five" has no day, or is the 19th. Asking again beats guessing.
        if after.len() > 1 && year(after, rules, today).is_some() {
            return None;
        }
        let (d, used) = day(after)?;
        Some((d, m, year(&after[used..], rules, today)?))
    } else {
        let (d, used) = day(before)?;
        (used == before.len()).then_some(())?;
        Some((d, m, year(after, rules, today)?))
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
    // "Oh three" is the third.
    if first == 0
        && let Some(unit) = words
            .get(1)
            .and_then(|w| number(w))
            .filter(|n| (1..10).contains(n))
    {
        return Some((i8::try_from(unit).ok()?, 2));
    }
    if is_tens(&words[0])
        && let Some(unit) = words.get(1).and_then(|w| number(w)).filter(|n| (1..10).contains(n))
        // "March twenty, two thousand": the "two" belongs to the year.
        && words.get(2).is_none_or(|w| w != "thousand")
    {
        return Some((i8::try_from(first + unit).ok()?, 2));
    }
    Some((i8::try_from(first).ok()?, 1))
}

fn year(words: &[String], rules: &Rules, today: Date) -> Option<i16> {
    spoken_year(words, rules, today).filter(|y| (1800..2200).contains(y))
}

fn spoken_year(words: &[String], rules: &Rules, today: Date) -> Option<i16> {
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
            return lead.checked_mul(value)?.checked_add(rest);
        }
    }
    // A lone digit is more likely a slip than a year.
    if let [w] = words
        && w.len() == 1
    {
        return None;
    }
    match groups(words)?[..] {
        [century @ 18..=20, rest] if rest >= 10 => Some(century * 100 + rest),
        [century @ 18..=20, 0, unit @ 0..=9] => Some(century * 100 + unit),
        [0, unit @ 0..=9] => Some(2000 + unit),
        [short @ 0..=99] => {
            let recent = 2000 + short;
            // "35" on a card could be the past or its expiry, so ask for all four digits.
            let unclear = !rules.not_future && (1..=20).contains(&(recent - today.year()));
            match recent > today.year() {
                _ if unclear => None,
                true => Some(recent - 100),
                false => Some(recent),
            }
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
