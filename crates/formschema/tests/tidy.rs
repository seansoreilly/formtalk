use std::sync::Mutex;

use async_trait::async_trait;
use formschema::{Error, FieldType, Form, TextModel, open, read, tidy};
use serde_json::{Value, json};

struct Script(Mutex<Vec<String>>);

#[async_trait]
impl TextModel for Script {
    async fn json(&self, _: &str, _: &Value) -> Result<String, Error> {
        self.0
            .lock()
            .unwrap()
            .pop()
            .ok_or_else(|| Error::Model("asked too often".into()))
    }
}

fn form() -> Form {
    read(
        &open(
            include_bytes!("../../../samples/patient-registration.pdf"),
            10,
        )
        .unwrap(),
    )
}

fn reply(form: &Form, change: impl Fn(&mut Value)) -> String {
    let mut fields: Vec<Value> = form
        .fields
        .iter()
        .map(|f| json!({ "id": f.id, "label": f.label, "question": format!("What is your {}?", f.label), "section": "About you", "type": f.kind, "required": false }))
        .collect();
    fields.iter_mut().for_each(change);
    json!({ "title": "Registration", "fields": fields }).to_string()
}

#[tokio::test]
async fn retries_once_then_keeps_facts_from_the_pdf() {
    let mut form = form();
    let before = form.clone();
    let good = reply(&form, |f| {
        if f["id"] == "sex" || f["id"] == "street" {
            f["type"] = json!(if f["id"] == "sex" { "text" } else { "choice" });
        }
    });
    let model = Script(Mutex::new(vec![good, "not json".into()]));
    tidy(&mut form, &model).await.unwrap();
    assert_eq!(form.title, "Registration");
    assert_eq!(form.sections.len(), 1);
    for (new, old) in form.fields.iter().zip(&before.fields) {
        assert_eq!(
            new.required, old.required,
            "{}: the model cannot make a field optional",
            new.id
        );
        assert_eq!(
            (new.kind, &new.options, new.bbox),
            (old.kind, &old.options, old.bbox),
            "{}",
            new.id
        );
    }
    assert_eq!(form.fields[1].kind, FieldType::Date);
}

#[tokio::test]
async fn leaves_the_form_alone_after_two_bad_replies() {
    let mut form = form();
    let before = form.clone();
    let invented = reply(&form, |f| {
        if f["id"] == "sex" {
            f["id"] = json!("credit_card");
        }
    });
    let model = Script(Mutex::new(vec![invented, "{}".into()]));
    assert!(tidy(&mut form, &model).await.is_err());
    assert_eq!(form, before);
}

#[tokio::test]
async fn a_new_type_must_fit_in_the_box() {
    let mut form = form();
    let street = form.fields.iter().position(|f| f.id == "street").unwrap();
    form.fields[street].validation.max_length = Some(2);
    let dated = reply(&form, |f| {
        if f["id"] == "street" {
            f["type"] = json!("date");
        }
    });
    tidy(&mut form, &Script(Mutex::new(vec![dated])))
        .await
        .unwrap();
    assert_eq!(form.fields[street].kind, FieldType::Text);
}
