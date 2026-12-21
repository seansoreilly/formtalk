//! Fillable forms that bend the rules.

use formschema::{FieldType, Form, Status, cut_off, open, read};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

/// One page holding the given fields. `link` runs once their ids are known.
fn pdf(fields: Vec<Dictionary>, link: impl Fn(&mut Document, &[ObjectId])) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let ids: Vec<ObjectId> = fields
        .into_iter()
        .enumerate()
        .map(|(i, mut field)| {
            let top = 700 - 40 * i as i64;
            field.set("Type", "Annot");
            field.set("Subtype", "Widget");
            field.set(
                "Rect",
                vec![100.into(), top.into(), 300.into(), (top + 20).into()],
            );
            doc.add_object(field)
        })
        .collect();
    let refs: Vec<Object> = ids.iter().map(|id| (*id).into()).collect();
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Annots" => refs.clone(),
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    doc.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into(),
    );
    let form = doc.add_object(dictionary! { "Fields" => refs });
    let catalog =
        doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages, "AcroForm" => form });
    doc.trailer.set("Root", catalog);
    link(&mut doc, &ids);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

fn field(kind: &str, name: &str) -> Dictionary {
    dictionary! { "FT" => kind, "T" => Object::string_literal(name) }
}

fn labels(form: &Form) -> Vec<&str> {
    form.fields.iter().map(|f| f.label.as_str()).collect()
}

fn answer(form: &mut Form, value: &str) {
    form.fields[0].value = Some(value.into());
    form.fields[0].status = Status::Answered;
}

fn name<'a>(dict: &'a Dictionary, key: &[u8]) -> &'a [u8] {
    dict.get(key).and_then(Object::as_name).unwrap()
}

fn widgets(pdf: &[u8]) -> Vec<Dictionary> {
    let doc = Document::load_mem(pdf).unwrap();
    let is_widget = |d: &&Dictionary| {
        d.get(b"Subtype")
            .and_then(Object::as_name)
            .unwrap_or_default()
            == b"Widget"
    };
    doc.objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(is_widget)
        .cloned()
        .collect()
}

#[test]
fn fields_with_one_name_are_one_question() {
    let original = pdf(vec![field("Tx", "Name"), field("Tx", "Name")], |_, _| {});
    let mut form = read(&open(&original, 10).unwrap());
    assert_eq!(labels(&form), ["Name"]);
    answer(&mut form, "Jane");
    let filled = widgets(&pdffill::fill(&original, &form).unwrap().pdf);
    assert_eq!(filled.len(), 2);
    assert!(filled.iter().all(|w| w.has(b"V") && w.has(b"AP")));
}

#[test]
fn a_tick_box_without_a_drawing_still_gets_ticked() {
    let original = pdf(vec![field("Btn", "Agree")], |_, _| {});
    let mut form = read(&open(&original, 10).unwrap());
    answer(&mut form, "Yes");
    let filled = widgets(&pdffill::fill(&original, &form).unwrap().pdf);
    assert_eq!(name(&filled[0], b"AS"), b"Yes");
    assert!(filled[0].has(b"AP"));
    answer(&mut form, "No");
    let filled = widgets(&pdffill::fill(&original, &form).unwrap().pdf);
    assert_eq!(name(&filled[0], b"AS"), b"Off");
}

#[test]
fn hidden_fields_are_not_asked_about() {
    let mut hidden = field("Tx", "Hidden");
    hidden.set("F", 2);
    let mut copy = field("Tx", "Name");
    copy.set("F", 2);
    let original = pdf(vec![field("Tx", "Name"), hidden, copy], |_, _| {});
    let mut form = read(&open(&original, 10).unwrap());
    assert_eq!(labels(&form), ["Name"]);
    answer(&mut form, "Jane");
    let filled = widgets(&pdffill::fill(&original, &form).unwrap().pdf);
    assert_eq!(filled.iter().filter(|w| w.has(b"V")).count(), 2);
}

#[test]
fn an_editable_list_takes_any_answer() {
    let options = vec![
        Object::string_literal("red"),
        Object::string_literal("green"),
    ];
    let mut list = field("Ch", "Colour");
    list.set("Opt", options);
    let mut editable = list.clone();
    editable.set("T", Object::string_literal("Other colour"));
    editable.set("Ff", (1 << 17) | (1 << 18));
    let form = read(&open(&pdf(vec![list, editable], |_, _| {}), 10).unwrap());
    assert_eq!(form.fields[0].kind, FieldType::Choice);
    assert_eq!(
        (form.fields[1].kind, &form.fields[1].options),
        (FieldType::Text, &None)
    );
}

#[test]
fn fields_that_contain_themselves_do_not_hang() {
    let names: Vec<Dictionary> = (0..20).map(|i| field("Tx", &format!("f{i}"))).collect();
    let original = pdf(names, |doc, ids| {
        let all: Vec<Object> = ids.iter().map(|id| (*id).into()).collect();
        for id in ids {
            doc.get_dictionary_mut(*id)
                .unwrap()
                .set("Kids", all.clone());
        }
    });
    let start = std::time::Instant::now();
    let _ = read(&open(&original, 10).unwrap());
    assert!(start.elapsed().as_secs() < 2);
}

#[test]
fn a_cut_off_file_is_noticed() {
    let original = pdf(vec![field("Tx", "Name")], |_, _| {});
    assert!(!cut_off(&original));
    assert!(cut_off(&original[..original.len() / 2]));
}

#[test]
fn labels_from_real_forms_make_sense() {
    let named = |kind, name, help: &str| {
        let mut f = field(kind, name);
        f.set("TU", Object::string_literal(help));
        f
    };
    let ticked = |mut f: Dictionary, state: &str| {
        let states = dictionary! { state => Object::Null, "Off" => Object::Null };
        f.set("AP", dictionary! { "N" => states });
        f
    };
    let mut day = named("Tx", "d", "Date of birth day");
    day.set("MaxLen", 2);
    let original = pdf(
        vec![
            named("Tx", "a", "Enter family name"),
            ticked(named("Btn", "b", "It is: Select if"), "Prescribed"),
            ticked(named("Btn", "c", "It is: Select if"), "Over the counter"),
            ticked(named("Btn", "e", "I agree"), "undefined"),
            day,
            field("Tx", "MobileNumber"),
            named("Tx", "g", "City, state and postcode"),
            named("Tx", "h", "Address (outside Australia) postcode"),
            named("Tx", "i", "DOB if born overseas"),
        ],
        |_, _| {},
    );
    let form = read(&open(&original, 10).unwrap());
    assert_eq!(
        labels(&form),
        [
            "family name",
            "It is: Prescribed",
            "It is: Over the counter",
            "I agree",
            "Date of birth day",
            "MobileNumber",
            "City, state and postcode",
            "Address (outside Australia) postcode",
            "DOB if born overseas",
        ]
    );
    let kinds: Vec<_> = form.fields.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds[4..],
        [
            FieldType::Text,
            FieldType::Phone,
            FieldType::Text,
            FieldType::Text,
            FieldType::Date,
        ]
    );
}

#[test]
fn internal_names_are_noticed_and_never_become_headings() {
    let long = |leaf: &str| field("Tx", &format!("Top[0].Page1[0].{leaf}"));
    let original = pdf(vec![long("f1_01[0]"), long("f1_02[0]")], |_, _| {});
    let form = read(&open(&original, 10).unwrap());
    assert!(formschema::unlabelled(&form));
    assert_eq!(form.sections.len(), 1);
    assert_eq!(form.sections[0].title, "General");
}

#[test]
fn question_numbers_stay_as_headings() {
    let original = pdf(
        vec![field("Tx", "Q2.Email"), field("Tx", "Q4.Email")],
        |_, _| {},
    );
    let form = read(&open(&original, 10).unwrap());
    let titles: Vec<_> = form.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Q2", "Q4"]);
}

#[test]
fn only_boxes_with_room_for_a_phone_number_ask_for_one() {
    let limited = |name, room| {
        let mut f = field("Tx", name);
        f.set("MaxLen", room);
        f
    };
    let original = pdf(vec![limited("Phone", 8), limited("Mobile", 10)], |_, _| {});
    let form = read(&open(&original, 10).unwrap());
    let kinds: Vec<_> = form.fields.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [FieldType::Text, FieldType::Phone]);
}

#[test]
fn a_card_expiry_is_a_month_and_year() {
    let original = pdf(
        vec![field("Tx", "Card valid to"), field("Tx", "Expiry date")],
        |_, _| {},
    );
    let form = read(&open(&original, 10).unwrap());
    let kinds: Vec<_> = form.fields.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [FieldType::Expiry, FieldType::Expiry]);
}
