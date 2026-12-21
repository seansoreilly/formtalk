//! Reads fillable fields.

use std::collections::{HashMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, decode_text_string};
use uuid::Uuid;

use crate::{
    Field, FieldType, Form, Rect, Section, Source, Status, TickBox, clean_label, fits, geometry,
    infer, question, slug, unique_id,
};

const READ_ONLY: i64 = 1;
const REQUIRED: i64 = 1 << 1;
const PUSH_BUTTON: i64 = 1 << 16;
const EDITABLE: i64 = 1 << 18;
pub const MULTILINE: i64 = 1 << 12;
pub const COMB: i64 = 1 << 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Button,
    Choice,
}

#[derive(Debug, Clone)]
pub struct Widget {
    pub id: ObjectId,
    pub page: u32,
    pub rect: Rect,
    /// Appearance name that means "ticked". Buttons only.
    pub on_state: Option<String>,
    pub hidden: bool,
}

#[derive(Debug, Clone)]
pub struct AcroField {
    pub id: ObjectId,
    /// Other objects with the same full name. A PDF treats them all as one field.
    pub twins: Vec<ObjectId>,
    pub name: String,
    pub tooltip: Option<String>,
    pub kind: Kind,
    pub flags: i64,
    pub max_len: Option<usize>,
    /// Pairs of stored value and displayed label.
    pub options: Vec<(String, String)>,
    pub widgets: Vec<Widget>,
}

#[derive(Clone, Default)]
struct Inherited {
    name: String,
    kind: Option<Vec<u8>>,
    flags: i64,
    max_len: Option<usize>,
}

pub fn fields(doc: &Document) -> Vec<AcroField> {
    let mut pages = HashMap::new();
    for (number, id) in doc.get_pages() {
        let annots = doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get_deref(b"Annots", doc).ok())
            .and_then(|a| a.as_array().ok());
        for annot in annots
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_reference().ok())
        {
            pages.insert(annot, number);
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for id in references(doc, form_dict(doc), b"Fields") {
        walk(
            doc,
            id,
            &Inherited::default(),
            &pages,
            0,
            &mut seen,
            &mut out,
        );
    }
    out
}

fn form_dict(doc: &Document) -> Option<&Dictionary> {
    doc.catalog()
        .ok()?
        .get_deref(b"AcroForm", doc)
        .ok()?
        .as_dict()
        .ok()
}

fn references(doc: &Document, dict: Option<&Dictionary>, key: &[u8]) -> Vec<ObjectId> {
    dict.and_then(|d| d.get_deref(key, doc).ok())
        .and_then(|o| o.as_array().ok())
        .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default()
}

fn text(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    let value = decode_text_string(dict.get_deref(key, doc).ok()?).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn walk(
    doc: &Document,
    id: ObjectId,
    parent: &Inherited,
    pages: &HashMap<ObjectId, u32>,
    depth: u8,
    seen: &mut HashSet<ObjectId>,
    out: &mut Vec<AcroField>,
) {
    let Ok(dict) = doc.get_dictionary(id) else {
        return;
    };
    // Broken or hostile files can point back at a field's own parents.
    if depth > 16 || !seen.insert(id) {
        return;
    }
    let mut here = parent.clone();
    if let Some(part) = text(doc, dict, b"T") {
        here.name = if here.name.is_empty() {
            part
        } else {
            format!("{}.{part}", here.name)
        };
    }
    let int = |key: &[u8]| dict.get_deref(key, doc).ok().and_then(|o| o.as_i64().ok());
    if let Some(kind) = dict
        .get_deref(b"FT", doc)
        .ok()
        .and_then(|o| o.as_name().ok())
    {
        here.kind = Some(kind.to_vec());
    }
    here.flags = int(b"Ff").unwrap_or(here.flags);
    here.max_len = int(b"MaxLen")
        .and_then(|n| usize::try_from(n).ok())
        .or(here.max_len);

    let kids = references(doc, Some(dict), b"Kids");
    let (named, plain): (Vec<_>, Vec<_>) = kids
        .into_iter()
        .partition(|k| doc.get_dictionary(*k).is_ok_and(|d| d.has(b"T")));
    for kid in named {
        walk(doc, kid, &here, pages, depth + 1, seen, out);
    }

    let kind = match here.kind.as_deref() {
        Some(b"Tx") => Kind::Text,
        Some(b"Btn") if here.flags & PUSH_BUTTON == 0 => Kind::Button,
        Some(b"Ch") => Kind::Choice,
        _ => return,
    };
    if here.flags & READ_ONLY != 0 || here.name.is_empty() {
        return;
    }
    let candidates = if plain.is_empty() { vec![id] } else { plain };
    let widgets: Vec<Widget> = candidates
        .into_iter()
        .filter_map(|w| widget(doc, w, pages))
        .collect();
    if widgets.is_empty() {
        return;
    }
    let options = options(doc, dict, kind, &widgets);
    if let Some(twin) = out
        .iter_mut()
        .find(|f| f.name == here.name && f.kind == kind)
    {
        twin.twins.push(id);
        twin.widgets.extend(widgets);
        for option in options {
            if !twin.options.contains(&option) {
                twin.options.push(option);
            }
        }
        return;
    }
    out.push(AcroField {
        id,
        twins: Vec::new(),
        tooltip: text(doc, dict, b"TU"),
        options,
        name: here.name,
        kind,
        flags: here.flags,
        max_len: here.max_len,
        widgets,
    });
}

fn widget(doc: &Document, id: ObjectId, pages: &HashMap<ObjectId, u32>) -> Option<Widget> {
    const HIDDEN: i64 = 1 << 1;
    let dict = doc.get_dictionary(id).ok()?;
    let flags = dict.get_deref(b"F", doc).and_then(Object::as_i64);
    let on_state = dict
        .get_deref(b"AP", doc)
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get_deref(b"N", doc))
        .and_then(Object::as_dict)
        .ok()
        .and_then(|n| n.iter().map(|(k, _)| k).find(|k| k.as_slice() != b"Off"))
        .map(|k| String::from_utf8_lossy(k).into_owned());
    Some(Widget {
        id,
        page: *pages.get(&id)?,
        rect: geometry::rect(doc, dict.get(b"Rect").ok()?)?,
        on_state,
        hidden: flags.unwrap_or(0) & HIDDEN != 0,
    })
}

fn options(
    doc: &Document,
    dict: &Dictionary,
    kind: Kind,
    widgets: &[Widget],
) -> Vec<(String, String)> {
    let listed: Vec<(String, String)> = dict
        .get_deref(b"Opt", doc)
        .and_then(Object::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|o| match doc.dereference(o).ok()?.1 {
                    Object::Array(pair) => Some((
                        decode_text_string(pair.first()?).ok()?,
                        decode_text_string(pair.get(1)?).ok()?,
                    )),
                    single => decode_text_string(single).ok().map(|s| (s.clone(), s)),
                })
                .collect()
        })
        .unwrap_or_default();
    if kind != Kind::Button {
        return listed;
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (i, w) in widgets.iter().enumerate() {
        let Some(state) = &w.on_state else { continue };
        if out.iter().all(|(s, _)| s != state) {
            let label = listed
                .get(i)
                .map_or_else(|| state.replace('_', " "), |(_, l)| l.clone());
            out.push((state.clone(), label));
        }
    }
    out
}

pub fn form(doc: &Document) -> Form {
    let mut out = Form {
        form_id: Uuid::new_v4(),
        title: title(doc),
        sections: Vec::new(),
        fields: Vec::new(),
    };
    let mut found = fields(doc);
    // Don't ask about boxes nobody can see. Hidden copies of a visible field still get filled in.
    for f in &mut found {
        f.widgets.retain(|w| !w.hidden);
    }
    found.retain(|f| !f.widgets.is_empty());
    // Reading order: page, then top to bottom, then left to right.
    found.sort_by(|a, b| {
        let key = |f: &AcroField| {
            (
                f.widgets[0].page,
                -(f.widgets[0].rect[3] / 6.0).round() as i64,
                f.widgets[0].rect[0] as i64,
            )
        };
        key(a).cmp(&key(b))
    });
    let labels: Vec<String> = found.iter().map(|f| own_label(f).0).collect();
    for f in found {
        let (group, leaf) = f.name.rsplit_once('.').unwrap_or(("", &f.name));
        let group = if readable(group) { group } else { "" };
        let section = if group.is_empty() {
            "general".to_owned()
        } else {
            slug(group)
        };
        if out.sections.iter().all(|s| s.id != section) {
            let title = if group.is_empty() {
                "General".to_owned()
            } else {
                sentence(group)
            };
            out.sections.push(Section {
                id: section.clone(),
                title,
            });
        }
        let (label, marked) = own_label(&f);
        let shared = labels.iter().filter(|l| **l == label).count() > 1;
        let label = match &f.options[..] {
            [(_, choice)] if shared && f.kind == Kind::Button => with_choice(label, choice),
            _ => label,
        };
        let (mut kind, mut validation) = infer(&label);
        if f.max_len.is_some_and(|room| !fits(kind, room)) {
            (kind, validation) = Default::default();
        }
        let mut options = None;
        // Where each option's tick goes, so the preview can show it.
        let boxes = if f.kind == Kind::Button && f.options.len() > 1 {
            let label = |w: &Widget| {
                f.options
                    .iter()
                    .find(|(state, _)| Some(state) == w.on_state.as_ref())
                    .map(|(_, l)| l.clone())
            };
            f.widgets
                .iter()
                .filter_map(|w| {
                    Some(TickBox {
                        option: label(w)?,
                        bbox: w.rect,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        match f.kind {
            Kind::Text => validation.max_length = f.max_len,
            Kind::Button if f.options.len() < 2 => kind = FieldType::YesNo,
            // The list is only a suggestion, so any answer is allowed.
            Kind::Choice if f.flags & EDITABLE != 0 => {}
            _ => {
                kind = FieldType::Choice;
                options = Some(
                    f.options
                        .iter()
                        .map(|(_, l)| l.clone())
                        .filter(|l| !l.trim().is_empty())
                        .collect(),
                );
            }
        }
        out.fields.push(Field {
            id: unique_id(leaf, &out.fields),
            question: question(&label, kind),
            label,
            section,
            kind,
            required: marked || f.flags & REQUIRED != 0,
            options,
            validation,
            source: Source::Acroform,
            page: f.widgets[0].page,
            bbox: f.widgets[0].rect,
            acroform_name: Some(f.name),
            boxes,
            value: None,
            status: Status::Empty,
        });
    }
    out
}

/// Form designers' containers, such as "TopmostSubform[0].Page1[0]", mean nothing to people.
/// Short ones like "Q5" do, and can be all that separates two fields.
fn readable(group: &str) -> bool {
    !group.contains('[') && group.contains(char::is_alphabetic)
}

fn own_label(f: &AcroField) -> (String, bool) {
    let leaf = f.name.rsplit('.').next().unwrap_or(&f.name);
    clean_label(f.tooltip.as_deref().map_or(leaf, instruction))
}

/// Help text written for the mouse: "Enter family name", "My title is: Select if".
fn instruction(tooltip: &str) -> &str {
    let mut text = tooltip.trim();
    for lead in ["please enter ", "enter "] {
        if let Some(start) = text.get(..lead.len())
            && start.eq_ignore_ascii_case(lead)
        {
            text = &text[lead.len()..];
        }
    }
    let end = text.len().saturating_sub("select if".len());
    match text.get(end..) {
        Some(tail) if end > 0 && tail.eq_ignore_ascii_case("select if") => &text[..end],
        _ => text,
    }
}

/// Several tick boxes can share one label, and differ only in what ticking them means.
fn with_choice(label: String, choice: &str) -> String {
    let choice = choice.replace('\u{fffd}', "");
    let choice = choice.trim();
    let word = choice
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ')
        .to_lowercase();
    let plain = [
        "yes", "true", "checked", "tick", "ticked", "selected", "choice",
    ];
    if word.len() < 3 || plain.contains(&&*word) || label.to_lowercase().contains(&word) {
        return label;
    }
    format!("{label}: {choice}")
}

fn sentence(name: &str) -> String {
    let words = name.replace(['_', '.'], " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn title(doc: &Document) -> String {
    doc.trailer
        .get_deref(b"Info", doc)
        .and_then(Object::as_dict)
        .ok()
        .and_then(|info| text(doc, info, b"Title"))
        .unwrap_or_else(|| "Your form".into())
}
