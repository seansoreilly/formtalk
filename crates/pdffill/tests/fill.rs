use formschema::{FieldType, Form, Status, acroform, merge, open, page_text, read};
use lopdf::{Document, Object, decode_text_string};

const REGISTRATION: &[u8] = include_bytes!("../../../samples/patient-registration.pdf");
const FLAT: &[u8] = include_bytes!("../../../samples/insurance-claim-flat.pdf");
const SCAN: &[u8] = include_bytes!("../../../samples/insurance-claim-scanned.pdf");
const LAYOUT: &str = include_str!("../../../samples/insurance-claim.layout.synthetic.json");

fn answer(form: &mut Form, id: &str, value: &str) {
    let field = form
        .fields
        .iter_mut()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("no field {id}"));
    field.value = Some(value.into());
    field.status = Status::Answered;
}

fn save(name: &str, pdf: &[u8]) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/filled");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(format!("{dir}/{name}"), pdf).unwrap();
}

fn stored(doc: &Document, name: &str) -> String {
    let field = acroform::fields(doc)
        .into_iter()
        .find(|f| f.name == name)
        .unwrap();
    match doc.get_dictionary(field.id).unwrap().get(b"V").unwrap() {
        Object::Name(n) => String::from_utf8(n.clone()).unwrap(),
        text => decode_text_string(text).unwrap(),
    }
}

#[test]
fn reads_the_fillable_sample() {
    let form = read(&open(REGISTRATION, 10).unwrap());
    let ids: Vec<&str> = form.fields.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(form.title, "Patient Registration");
    assert_eq!(
        ids,
        [
            "full_name",
            "date_of_birth",
            "sex",
            "email",
            "mobile",
            "street",
            "suburb",
            "state",
            "postcode",
            "medicare_number",
            "medicare_irn",
            "card_expiry",
            "contact_name",
            "relationship",
            "contact_phone",
            "allergies",
            "medicines",
            "interpreter"
        ]
    );
    let kind = |id: &str| form.fields.iter().find(|f| f.id == id).unwrap().kind;
    assert_eq!(kind("date_of_birth"), FieldType::Date);
    assert_eq!(kind("medicare_number"), FieldType::Medicare);
    assert_eq!(kind("medicare_irn"), FieldType::MedicareIrn);
    assert_eq!(kind("contact_phone"), FieldType::Phone);
    assert_eq!(kind("street"), FieldType::Text);
    assert_eq!(kind("sex"), FieldType::Choice);
    assert_eq!(kind("interpreter"), FieldType::YesNo);
    assert_eq!(form.fields.iter().filter(|f| f.required).count(), 12);
    assert_eq!(form.sections.len(), 5);
    let sex = form.fields.iter().find(|f| f.id == "sex").unwrap();
    assert_eq!(
        (sex.boxes[1].option.as_str(), sex.boxes[1].bbox[0]),
        ("Female", 300.0)
    );
}

#[test]
fn guidance_text_is_readable() {
    let pages = page_text(&open(REGISTRATION, 10).unwrap());
    assert!(
        pages[1].1.contains("Individual Reference Number"),
        "{:?}",
        pages[1]
    );
}

#[test]
fn fills_the_fillable_sample_and_reads_it_back() {
    let mut form = read(&open(REGISTRATION, 10).unwrap());
    for (id, value) in [
        ("full_name", "José O'Citizen"),
        ("date_of_birth", "03/03/1985"),
        ("sex", "Prefer not to say"),
        ("state", "NSW"),
        ("medicare_number", "2123 45670 1"),
        (
            "medicines",
            "Vitamin D 1000 units daily, salbutamol inhaler when needed, and a long list that has to wrap onto another line",
        ),
        ("interpreter", "Yes"),
        ("relationship", "姉"),
    ] {
        answer(&mut form, id, value);
    }
    let filled = pdffill::fill(REGISTRATION, &form).unwrap();
    save("registration.pdf", &filled.pdf);
    assert_eq!(filled.unsupported, ["relationship"]);

    let doc = Document::load_mem(&filled.pdf).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    assert_eq!(stored(&doc, "personal.full_name"), "José O'Citizen");
    assert_eq!(stored(&doc, "personal.sex"), "Prefer_not_to_say");
    assert_eq!(stored(&doc, "address.state"), "NSW");
    assert_eq!(stored(&doc, "health.interpreter"), "Yes");
    assert_eq!(stored(&doc, "emergency.relationship"), "姉");
    let sex = acroform::fields(&doc)
        .into_iter()
        .find(|f| f.name == "personal.sex")
        .unwrap();
    let ticked = sex.widgets.iter().filter(|w| {
        doc.get_dictionary(w.id)
            .unwrap()
            .get(b"AS")
            .unwrap()
            .as_name()
            .unwrap()
            != b"Off"
    });
    assert_eq!(ticked.count(), 1);
}

#[test]
fn places_answers_on_flat_and_scanned_forms() {
    for (name, original) in [("flat.pdf", FLAT), ("scan.pdf", SCAN)] {
        let doc = open(original, 10).unwrap();
        let mut form = read(&doc);
        assert!(form.fields.is_empty());
        merge(&mut form, &doc, &serde_json::from_str(LAYOUT).unwrap());

        let ids: Vec<&str> = form.fields.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "full_name",
                "date_of_birth",
                "phone",
                "email",
                "date_of_incident",
                "place_of_incident",
                "type_of_claim",
                "amount_claimed"
            ]
        );
        assert_eq!(form.title, "Insurance Claim");
        assert_eq!(
            form.sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>(),
            ["Member details", "Claim details"]
        );
        let claim = &form.fields[6];
        assert_eq!(
            claim.options.as_deref().unwrap(),
            ["Dental", "Optical", "Hospital"]
        );
        assert!(
            (claim.boxes[0].bbox[0] - 200.0).abs() < 0.5,
            "{:?}",
            claim.boxes
        );

        for field in form.fields.iter().filter(|f| f.boxes.is_empty()) {
            // The printed boxes run from x = 200 to 540.
            assert!(
                field.bbox[0] >= 199.5 && field.bbox[2] <= 560.0,
                "{}: {:?}",
                field.id,
                field.bbox
            );
        }

        answer(&mut form, "full_name", "Jane Citizen");
        answer(&mut form, "type_of_claim", "Optical");
        answer(&mut form, "amount_claimed", "$240.00");
        let filled = pdffill::fill(original, &form).unwrap();
        save(name, &filled.pdf);
        let doc = Document::load_mem(&filled.pdf).unwrap();
        let page = doc.get_pages()[&1];
        let drawn = String::from_utf8_lossy(&doc.get_page_content(page)).into_owned();
        assert!(
            drawn.contains("4A616E6520436974697A656E"),
            "name is drawn on the page"
        );
    }
}

#[test]
fn rejects_files_it_cannot_fill() {
    assert!(open(b"hello", 10).is_err());
    assert!(open(b"%PDF-1.7 nonsense", 10).is_err());
    assert!(open(REGISTRATION, 1).is_err());
}
