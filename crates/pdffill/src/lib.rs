//! Writes answers into the original PDF.

mod text;

use std::collections::BTreeMap;

use formschema::{
    Field, Form, Rect, Source,
    acroform::{self, AcroField, COMB, Kind, MULTILINE},
    geometry::{PageBox, inherited},
};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary, text_string};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not write the PDF: {0}")]
    Pdf(#[from] lopdf::Error),
    #[error("could not write the PDF: {0}")]
    Io(#[from] std::io::Error),
}

pub struct Filled {
    pub pdf: Vec<u8>,
    /// Fields with characters the form's font can't show. They print as "?".
    pub unsupported: Vec<String>,
}

pub fn fill(original: &[u8], form: &Form) -> Result<Filled, Error> {
    let mut doc = Document::load_mem(original)?;
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let answered = || {
        form.fields
            .iter()
            .filter_map(|f| Some((f, f.value.as_deref().filter(|v| !v.is_empty())?)))
    };

    let known = acroform::fields(&doc);
    let mut overlay: BTreeMap<u32, String> = BTreeMap::new();
    let mut used_acroform = false;
    for (field, value) in answered() {
        match field.source {
            Source::Acroform => {
                if let Some(target) = known
                    .iter()
                    .find(|k| Some(&k.name) == field.acroform_name.as_ref())
                {
                    set_field(&mut doc, target, field, value, font)?;
                    used_acroform = true;
                }
            }
            Source::Layout => {
                if let Some(id) = doc.get_pages().get(&field.page) {
                    let rotate = PageBox::of(&doc, *id).rotate;
                    overlay
                        .entry(field.page)
                        .or_default()
                        .push_str(&stamp(field, value, rotate));
                }
            }
        }
    }
    for (page, commands) in overlay {
        if let Some(id) = doc.get_pages().get(&page).copied() {
            draw_over(&mut doc, id, &commands, font)?;
        }
    }
    if used_acroform {
        finish_acroform(&mut doc)?;
    }
    let unsupported = answered()
        .filter(|(_, v)| !text::encode(v).1)
        .map(|(f, _)| f.id.clone())
        .collect();
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf)?;
    Ok(Filled { pdf, unsupported })
}

fn set_field(
    doc: &mut Document,
    target: &AcroField,
    field: &Field,
    value: &str,
    font: ObjectId,
) -> Result<(), Error> {
    if target.kind == Kind::Button {
        let wanted = if target.options.len() < 2 {
            (value == "Yes").then(|| {
                let state = target.widgets.iter().find_map(|w| w.on_state.clone());
                state.unwrap_or_else(|| "Yes".into())
            })
        } else {
            target
                .options
                .iter()
                .find(|(_, label)| label == value)
                .map(|(state, _)| state.clone())
        };
        let state = wanted.unwrap_or_else(|| "Off".into());
        for id in target.twins.iter().chain([&target.id]) {
            doc.get_dictionary_mut(*id)?
                .set("V", Object::Name(state.clone().into_bytes()));
        }
        for widget in &target.widgets {
            // Some boxes come without a drawing of their tick, so add one.
            let bare = widget.on_state.is_none() && target.options.len() < 2 && state != "Off";
            if bare {
                let (w, h) = size(&widget.rect);
                let look = doc.add_object(appearance(w, h, text::tick(w, h), None));
                let looks = dictionary! { state.as_str() => look };
                doc.get_dictionary_mut(widget.id)?
                    .set("AP", dictionary! { "N" => looks });
            }
            let on = bare || widget.on_state.as_ref() == Some(&state);
            let name = if on { state.as_bytes() } else { b"Off" };
            doc.get_dictionary_mut(widget.id)?
                .set("AS", Object::Name(name.to_vec()));
        }
        return Ok(());
    }
    let mut shown = value.to_owned();
    if target
        .max_len
        .is_some_and(|max| shown.chars().count() > max)
        && field.kind != formschema::FieldType::Text
    {
        // Fixed-length boxes, such as ten Medicare digits, leave no room for spacing.
        shown.retain(char::is_alphanumeric);
    }
    let stored = target
        .options
        .iter()
        .find(|(_, label)| *label == shown)
        .map_or(&shown, |(stored, _)| stored);
    for id in target.twins.iter().chain([&target.id]) {
        doc.get_dictionary_mut(*id)?.set("V", text_string(stored));
    }
    let comb = target.max_len.filter(|_| target.flags & COMB != 0);
    for widget in &target.widgets {
        let (w, h) = size(&widget.rect);
        let drawing = text::draw(&shown, w, h, target.flags & MULTILINE != 0, comb);
        let content = format!("/Tx BMC\nq\n0 0 {w:.2} {h:.2} re W n\n{drawing}Q\nEMC\n");
        let look = doc.add_object(appearance(w, h, content, Some(font)));
        doc.get_dictionary_mut(widget.id)?
            .set("AP", dictionary! { "N" => look });
    }
    Ok(())
}

fn appearance(w: f32, h: f32, content: String, font: Option<ObjectId>) -> Stream {
    let resources = font.map_or_else(
        Dictionary::new,
        |font| dictionary! { "Font" => dictionary! { "FTHelv" => font } },
    );
    Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Resources" => resources,
        },
        content.into_bytes(),
    )
}

fn finish_acroform(doc: &mut Document) -> Result<(), Error> {
    let entry = doc.catalog()?.get(b"AcroForm")?.clone();
    let form = match entry {
        Object::Reference(id) => doc.get_dictionary_mut(id)?,
        _ => doc.catalog_mut()?.get_mut(b"AcroForm")?.as_dict_mut()?,
    };
    form.set("NeedAppearances", true);
    // An XFA copy of the form would hide these answers in Acrobat.
    form.remove(b"XFA");
    Ok(())
}

fn size(r: &Rect) -> (f32, f32) {
    (r[2] - r[0], r[3] - r[1])
}

/// Drawing commands for one answer on a form without fillable fields.
fn stamp(field: &Field, value: &str, rotate: i64) -> String {
    let place = |r: &Rect, drawing: &dyn Fn(f32, f32) -> String| {
        let (w, h) = size(r);
        // Turn the drawing so it reads the right way up on a rotated page.
        let (matrix, w, h) = match rotate {
            90 => (format!("0 1 -1 0 {:.2} {:.2}", r[2], r[1]), h, w),
            180 => (format!("-1 0 0 -1 {:.2} {:.2}", r[2], r[3]), w, h),
            270 => (format!("0 -1 1 0 {:.2} {:.2}", r[0], r[3]), h, w),
            _ => (format!("1 0 0 1 {:.2} {:.2}", r[0], r[1]), w, h),
        };
        format!("q {matrix} cm\n{}Q\n", drawing(w, h))
    };
    if field.boxes.is_empty() {
        return place(&field.bbox, &|w, h| text::draw(value, w, h, h > 30.0, None));
    }
    field
        .boxes
        .iter()
        .filter(|b| b.option == value)
        .map(|b| place(&b.bbox, &text::tick))
        .collect()
}

/// Appends drawing commands without letting the page's own graphics state affect them.
fn draw_over(
    doc: &mut Document,
    page: ObjectId,
    commands: &str,
    font: ObjectId,
) -> Result<(), Error> {
    // Resources may be inherited, so copy the effective ones rather than replacing them.
    let mut resources = inherited(doc, page, b"Resources")
        .and_then(|r| r.as_dict().ok())
        .cloned()
        .unwrap_or_default();
    let mut fonts: Dictionary = resources
        .get_deref(b"Font", doc)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    fonts.set("FTHelv", font);
    resources.set("Font", fonts);

    let existing = match doc.get_dictionary(page)?.get(b"Contents") {
        Ok(contents) => match doc.dereference(contents)?.1 {
            Object::Array(parts) => parts.clone(),
            _ => vec![contents.clone()],
        },
        Err(_) => Vec::new(),
    };
    let before = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let after = doc.add_object(Stream::new(
        Dictionary::new(),
        format!("\nQ\n{commands}").into_bytes(),
    ));
    let mut contents = vec![before.into()];
    contents.extend(existing);
    contents.push(after.into());
    let dict = doc.get_dictionary_mut(page)?;
    dict.set("Resources", resources);
    dict.set("Contents", contents);
    Ok(())
}
