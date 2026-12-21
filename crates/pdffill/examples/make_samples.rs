//! Builds the synthetic sample forms.
//!
//! `make_samples forms DIR` writes the fillable form and a flat claim form.
//! `make_samples scan IN.jpg WIDTH HEIGHT OUT.pdf` wraps a picture of a page as a PDF.

use std::{error::Error, fs};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary, text_string};

enum Input {
    Text,
    Lines,
    Tick,
    Radio(&'static [&'static str]),
    List(&'static [&'static str]),
}
use Input::{Lines, List, Radio, Text, Tick};

type Row = (&'static str, &'static str, bool, Input);
type Group = (&'static str, &'static str, Vec<Row>);

const STATES: &[&str] = &["NSW", "VIC", "QLD", "SA", "WA", "TAS", "ACT", "NT"];

fn registration() -> Vec<Group> {
    vec![
        (
            "personal",
            "Personal details",
            vec![
                ("full_name", "Full name", true, Text),
                ("date_of_birth", "Date of birth", true, Text),
                (
                    "sex",
                    "Sex",
                    false,
                    Radio(&["Male", "Female", "Prefer not to say"]),
                ),
                ("email", "Email", true, Text),
                ("mobile", "Mobile phone", true, Text),
            ],
        ),
        (
            "address",
            "Address",
            vec![
                ("street", "Street address", true, Text),
                ("suburb", "Suburb", true, Text),
                ("state", "State", true, List(STATES)),
                ("postcode", "Postcode", true, Text),
            ],
        ),
        (
            "medicare",
            "Medicare",
            vec![
                ("medicare_number", "Medicare card number", true, Text),
                ("medicare_irn", "Medicare IRN", true, Text),
                ("card_expiry", "Card valid to", false, Text),
            ],
        ),
        (
            "emergency",
            "Emergency contact",
            vec![
                ("contact_name", "Contact name", true, Text),
                ("relationship", "Relationship to you", false, Text),
                ("contact_phone", "Contact phone", true, Text),
            ],
        ),
        (
            "health",
            "Health",
            vec![
                ("allergies", "Allergies", false, Text),
                ("medicines", "Current medicines", false, Lines),
                ("interpreter", "I need an interpreter", false, Tick),
            ],
        ),
    ]
}

fn claim() -> Vec<Group> {
    vec![
        (
            "member",
            "Member details",
            vec![
                ("name", "Full name", true, Text),
                ("dob", "Date of birth", true, Text),
                ("phone", "Phone", true, Text),
                ("email", "Email", false, Text),
            ],
        ),
        (
            "incident",
            "Claim details",
            vec![
                ("date", "Date of incident", true, Text),
                ("place", "Place of incident", true, Text),
                (
                    "type",
                    "Type of claim",
                    true,
                    Radio(&["Dental", "Optical", "Hospital"]),
                ),
                ("amount", "Amount claimed", true, Text),
            ],
        ),
    ]
}

const NOTES: &[(&str, &str)] = &[
    (
        "How to complete this form",
        "Answer every question marked with a star. Leave a question blank if it is optional and does not apply to you. This is a sample form. Use made-up details only.",
    ),
    (
        "Medicare card number and IRN",
        "Your Medicare card number is the ten digit number across the front of your card. The IRN, or Individual Reference Number, is the single digit printed to the left of your name. It shows which person on the card you are.",
    ),
    (
        "Card valid to",
        "This is the month and year printed at the bottom of your Medicare card.",
    ),
    (
        "Emergency contact",
        "Choose an adult we can call if you become unwell during a visit. Ask them first. They do not need to live with you.",
    ),
    (
        "Current medicines",
        "List everything you take regularly, including vitamins, inhalers, creams and medicines you buy without a prescription. Include the strength if you know it.",
    ),
    (
        "Interpreter",
        "Interpreters are free and confidential. Tick the box and we will ask for your preferred language when we confirm your appointment.",
    ),
];

struct Page {
    content: String,
    annots: Vec<Object>,
}

fn show(content: &mut String, font: &str, size: f32, x: f32, y: f32, text: &str) {
    let text = text
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    *content += &format!("BT /{font} {size} Tf 0.1 g {x} {y} Td ({text}) Tj ET\n");
}

fn frame(content: &mut String, x: f32, y: f32, w: f32, h: f32) {
    *content += &format!("0.55 G 0.7 w {x} {y} {w} {h} re S\n");
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Object {
    vec![x.into(), y.into(), (x + w).into(), (y + h).into()].into()
}

fn button_look(doc: &mut Document, state: &str) -> Dictionary {
    let look = |content: &str| {
        Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 12.into(), 12.into()] },
            content.as_bytes().to_vec(),
        )
    };
    let on = doc.add_object(look("0 G 1.5 w 2.4 6 m 5 2.9 l 9.8 9.6 l S"));
    let off = doc.add_object(look(""));
    let mut states = Dictionary::new();
    states.set(state, on);
    states.set("Off", off);
    dictionary! { "N" => states }
}

fn draw_form(
    doc: &mut Document,
    title: &str,
    groups: Vec<Group>,
    fillable: bool,
) -> (Page, Vec<Object>) {
    let mut page = Page {
        content: String::new(),
        annots: Vec::new(),
    };
    let mut roots = Vec::new();
    show(&mut page.content, "Bold", 20.0, 50.0, 785.0, title);
    show(
        &mut page.content,
        "Body",
        9.0,
        50.0,
        768.0,
        "Sample form for a software demo. Use made-up details only. Questions marked * must be answered.",
    );
    let mut y = 742.0;
    for (group, heading, rows) in groups {
        show(&mut page.content, "Bold", 13.0, 50.0, y, heading);
        y -= 26.0;
        let parent = doc.new_object_id();
        let mut kids: Vec<Object> = Vec::new();
        for (name, label, required, input) in rows {
            let star = if required { " *" } else { "" };
            show(
                &mut page.content,
                "Body",
                10.5,
                50.0,
                y + 5.0,
                &format!("{label}{star}"),
            );
            let tall = if matches!(input, Lines) { 40.0 } else { 18.0 };
            let base = dictionary! {
                "T" => text_string(name), "TU" => text_string(label), "Parent" => parent,
                "Ff" => i64::from(required) << 1,
            };
            let id = doc.new_object_id();
            match input {
                Text | Lines | List(_) => {
                    let bottom = y + 18.0 - tall;
                    frame(&mut page.content, 200.0, bottom, 340.0, tall);
                    let mut field = base;
                    field.extend(&dictionary! {
                        "Type" => "Annot", "Subtype" => "Widget", "F" => 4,
                        "Rect" => rect(200.0, bottom, 340.0, tall), "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
                    });
                    match input {
                        List(options) => {
                            field.set("FT", "Ch");
                            field.set("Ff", (1_i64 << 17) | (i64::from(required) << 1));
                            field.set(
                                "Opt",
                                options.iter().map(|o| text_string(o)).collect::<Vec<_>>(),
                            );
                        }
                        Lines => {
                            field.set("FT", "Tx");
                            field.set("Ff", (1_i64 << 12) | (i64::from(required) << 1));
                        }
                        _ => field.set("FT", "Tx"),
                    }
                    doc.set_object(id, field);
                    page.annots.push(id.into());
                }
                Tick => {
                    frame(&mut page.content, 200.0, y + 2.0, 12.0, 12.0);
                    let mut field = base;
                    field.extend(&dictionary! {
                        "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "FT" => "Btn", "V" => "Off", "AS" => "Off",
                        "Rect" => rect(200.0, y + 2.0, 12.0, 12.0), "AP" => button_look(doc, "Yes"),
                    });
                    doc.set_object(id, field);
                    page.annots.push(id.into());
                }
                Radio(options) => {
                    let mut buttons: Vec<Object> = Vec::new();
                    for (i, option) in options.iter().enumerate() {
                        let x = 200.0 + 100.0 * i as f32;
                        frame(&mut page.content, x, y + 2.0, 12.0, 12.0);
                        show(&mut page.content, "Body", 10.5, x + 18.0, y + 5.0, option);
                        let look = button_look(doc, &option.replace(' ', "_"));
                        let button = doc.add_object(dictionary! {
                            "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "Parent" => id, "AS" => "Off",
                            "Rect" => rect(x, y + 2.0, 12.0, 12.0), "AP" => look,
                        });
                        buttons.push(button.into());
                        page.annots.push(button.into());
                    }
                    let mut field = base;
                    field.extend(&dictionary! {
                        "FT" => "Btn", "Ff" => (1_i64 << 15) | (1 << 14) | (i64::from(required) << 1), "V" => "Off", "Kids" => buttons,
                    });
                    doc.set_object(id, field);
                }
            }
            kids.push(id.into());
            y -= tall + 9.0;
        }
        doc.set_object(
            parent,
            dictionary! { "T" => text_string(group), "Kids" => kids },
        );
        roots.push(parent.into());
        y -= 10.0;
    }
    if !fillable {
        page.annots.clear();
        roots.clear();
    }
    (page, roots)
}

fn draw_notes() -> Page {
    let mut content = String::new();
    show(&mut content, "Bold", 20.0, 50.0, 785.0, "Notes to help you");
    let mut y = 750.0;
    for (heading, body) in NOTES {
        show(&mut content, "Bold", 13.0, 50.0, y, heading);
        y -= 18.0;
        let mut line = String::new();
        for word in body.split(' ') {
            if line.len() + word.len() > 90 {
                show(&mut content, "Body", 10.5, 50.0, y, &line);
                y -= 15.0;
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line += word;
        }
        show(&mut content, "Body", 10.5, 50.0, y, &line);
        y -= 32.0;
    }
    Page {
        content,
        annots: Vec::new(),
    }
}

fn finish(
    mut doc: Document,
    title: &str,
    pages: Vec<Page>,
    roots: Vec<Object>,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    let font = |name: &str| dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name, "Encoding" => "WinAnsiEncoding" };
    let body: ObjectId = doc.add_object(font("Helvetica"));
    let bold = doc.add_object(font("Helvetica-Bold"));
    let tree = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for page in pages {
        let content = doc.add_object(Stream::new(Dictionary::new(), page.content.into_bytes()));
        kids.push(doc.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => content, "Annots" => page.annots }).into());
    }
    // Resources sit on the page tree on purpose, so tests cover inherited ones.
    doc.set_object(
        tree,
        dictionary! {
            "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "Body" => body, "Bold" => bold } },
        },
    );
    let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => tree, "Lang" => Object::string_literal("en-AU") };
    if !roots.is_empty() {
        catalog.set(
            "AcroForm",
            dictionary! {
                "Fields" => roots, "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
                "DR" => dictionary! { "Font" => dictionary! { "Helv" => body } },
            },
        );
    }
    let catalog = doc.add_object(catalog);
    let info = doc.add_object(dictionary! { "Title" => text_string(title) });
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Info", info);
    doc.save(path)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["forms", dir] => {
            let mut doc = Document::with_version("1.7");
            let (page, roots) = draw_form(&mut doc, "Patient Registration", registration(), true);
            finish(
                doc,
                "Patient Registration",
                vec![page, draw_notes()],
                roots,
                &format!("{dir}/patient-registration.pdf"),
            )?;
            let mut doc = Document::with_version("1.7");
            let (page, roots) = draw_form(&mut doc, "Insurance Claim", claim(), false);
            finish(
                doc,
                "Insurance Claim",
                vec![page],
                roots,
                &format!("{dir}/insurance-claim-flat.pdf"),
            )
        }
        ["scan", jpeg, width, height, out] => {
            let (width, height): (i64, i64) = (width.parse()?, height.parse()?);
            let mut doc = Document::with_version("1.7");
            let image = doc.add_object(Stream::new(
                dictionary! {
                    "Type" => "XObject", "Subtype" => "Image", "Width" => width, "Height" => height,
                    "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode",
                },
                fs::read(jpeg)?,
            ));
            let content = doc.add_object(Stream::new(
                Dictionary::new(),
                b"q 595 0 0 842 0 0 cm /Scan Do Q".to_vec(),
            ));
            let tree = doc.new_object_id();
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => tree, "Contents" => content,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Resources" => dictionary! { "XObject" => dictionary! { "Scan" => image } },
            });
            doc.set_object(
                tree,
                dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] },
            );
            let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
            doc.trailer.set("Root", catalog);
            doc.save(out)?;
            Ok(())
        }
        _ => Err("usage: make_samples forms DIR | scan IN.jpg WIDTH HEIGHT OUT.pdf".into()),
    }
}
