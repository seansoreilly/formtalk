use crate::{Invalid, Validated, tokens};

/// Reads digits written or spoken one at a time, including "double" and "triple".
fn read(input: &str) -> Option<String> {
    let mut out = String::new();
    let mut repeat = 1;
    for token in tokens(input) {
        let digit = match token.as_str() {
            "double" => {
                repeat = 2;
                continue;
            }
            "triple" => {
                repeat = 3;
                continue;
            }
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
            t if t.bytes().all(|b| b.is_ascii_digit()) => t,
            _ => return None,
        };
        if repeat > 1 && digit.len() != 1 {
            return None;
        }
        out.push_str(&digit.repeat(repeat));
        repeat = 1;
    }
    (repeat == 1 && !out.is_empty()).then_some(out)
}

pub fn phone(input: &str) -> Validated {
    let bad = || {
        Invalid::new(
            "That doesn't look like an Australian phone number. It should have ten digits, starting with the area code or zero four.",
        )
    };
    let mut d = read(input).ok_or_else(bad)?;
    if d.len() == 11 && d.starts_with("61") {
        d.replace_range(..2, "0");
    }
    if d.len() != 10 {
        return Err(bad());
    }
    match &d[..2] {
        "04" => Ok(format!("{} {} {}", &d[..4], &d[4..7], &d[7..])),
        "02" | "03" | "07" | "08" => Ok(format!("({}) {} {}", &d[..2], &d[2..6], &d[6..])),
        _ => Err(bad()),
    }
}

pub fn postcode(input: &str) -> Validated {
    read(input)
        .filter(|d| d.len() == 4)
        .ok_or_else(|| Invalid::new("A postcode has four digits."))
}

pub fn medicare(input: &str) -> Validated {
    let d = read(input)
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
