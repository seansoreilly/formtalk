//! Helvetica text in WinAnsi encoding.

/// Widths of ASCII 32 to 126 in Helvetica, in thousandths of the font size.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Encodes text, returning `false` if any character had to be replaced.
pub fn encode(text: &str) -> (Vec<u8>, bool) {
    let mut complete = true;
    let bytes = text
        .chars()
        .map(|c| match c {
            ' '..='~' | '\u{a0}'..='\u{ff}' => c as u8,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201c}' => 0x93,
            '\u{201d}' => 0x94,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{20ac}' => 0x80,
            _ => {
                complete = false;
                b'?'
            }
        })
        .collect();
    (bytes, complete)
}

pub fn width(bytes: &[u8], size: f32) -> f32 {
    let units: u32 = bytes
        .iter()
        .map(|b| {
            u32::from(
                WIDTHS
                    .get(usize::from(b.wrapping_sub(32)))
                    .copied()
                    .unwrap_or(600),
            )
        })
        .sum();
    units as f32 / 1000.0 * size
}

pub fn wrap(text: &str, size: f32, max: f32) -> Vec<Vec<u8>> {
    let mut lines: Vec<Vec<u8>> = vec![Vec::new()];
    for word in text.split_whitespace() {
        let (word, _) = encode(word);
        let line = lines.last_mut().expect("starts with one line");
        let mut longer = line.clone();
        if !longer.is_empty() {
            longer.push(b' ');
        }
        longer.extend_from_slice(&word);
        if line.is_empty() || width(&longer, size) <= max {
            *line = longer;
        } else {
            lines.push(word);
        }
    }
    lines
}

/// A PDF hex string, which needs no escaping.
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::from("<"), |s, b| format!("{s}{b:02X}"))
        + ">"
}

/// Drawing commands for text in a `w` by `h` box whose bottom left is the origin.
pub fn draw(text: &str, w: f32, h: f32, multiline: bool, comb: Option<usize>) -> String {
    let pad = 2.0_f32.min(w / 10.0);
    let room = w - 2.0 * pad;
    if let Some(cells) = comb.filter(|n| *n > 0) {
        let size = (h * 0.7).clamp(4.0, 12.0);
        let cell = w / cells as f32;
        let y = (h - size * 0.7) / 2.0;
        return encode(text)
            .0
            .iter()
            .enumerate()
            .fold(String::new(), |out, (i, b)| {
                let x = cell * (i as f32 + 0.5) - width(&[*b], size) / 2.0;
                out + &format!(
                    "BT /FTHelv {size:.2} Tf 0 g {x:.2} {y:.2} Td {} Tj ET\n",
                    hex(&[*b])
                )
            });
    }
    let mut size = if multiline {
        10.0
    } else {
        (h * 0.7).clamp(4.0, 11.0)
    };
    let lines = loop {
        let lines = if multiline {
            wrap(text, size, room)
        } else {
            vec![encode(text).0]
        };
        let fits = lines.iter().all(|l| width(l, size) <= room)
            && (!multiline || lines.len() as f32 * size * 1.2 <= h);
        if fits || size <= 4.0 {
            break lines;
        }
        size -= 0.5;
    };
    let mut y = if multiline {
        h - size
    } else {
        (h - size * 0.7) / 2.0
    };
    let mut out = String::new();
    for line in lines {
        out += &format!(
            "BT /FTHelv {size:.2} Tf 0 g {pad:.2} {y:.2} Td {} Tj ET\n",
            hex(&line)
        );
        y -= size * 1.2;
    }
    out
}

/// A tick drawn as a line, so it needs no symbol font.
pub fn tick(w: f32, h: f32) -> String {
    let s = w.min(h);
    let (x, y) = ((w - s) / 2.0, (h - s) / 2.0);
    let at = |a: f32, b: f32| format!("{:.2} {:.2}", x + s * a, y + s * b);
    format!(
        "0 G {:.2} w 1 J 1 j {} m {} l {} l S\n",
        (s * 0.12).max(0.8),
        at(0.2, 0.5),
        at(0.42, 0.24),
        at(0.82, 0.8)
    )
}
