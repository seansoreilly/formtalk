use jiff::civil::{Date, date};
use validators::{FieldType as T, Rules, validate};

const TODAY: Date = date(2026, 12, 21);

fn check(kind: T, rules: &Rules, input: &str) -> Result<String, String> {
    validate(kind, rules, input, TODAY).map_err(|e| e.reason)
}

fn table(kind: T, rules: &Rules, ok: &[(&str, &str)], bad: &[&str]) {
    for (input, want) in ok {
        assert_eq!(
            check(kind, rules, input).as_deref(),
            Ok(*want),
            "{kind:?}: {input}"
        );
    }
    for input in bad {
        assert!(
            check(kind, rules, input).is_err(),
            "{kind:?} should reject: {input}"
        );
    }
}

#[test]
fn dates() {
    let dob = Rules {
        not_future: true,
        min_age: Some(0),
        max_age: Some(120),
        ..Rules::default()
    };
    table(
        T::Date,
        &dob,
        &[
            ("3/3/1985", "03/03/1985"),
            ("03-11-1985", "03/11/1985"),
            ("1985-03-04", "04/03/1985"),
            ("3 March 1985", "03/03/1985"),
            ("March 3rd, 1985", "03/03/1985"),
            ("third of March eighty-five", "03/03/1985"),
            ("the third of March nineteen eighty five", "03/03/1985"),
            ("twenty-first of June two thousand and four", "21/06/2004"),
            ("June twenty first twenty twenty", "21/06/2020"),
            ("March twenty two thousand and four", "20/03/2004"),
            ("1 Jan twenty oh four", "01/01/2004"),
            ("29 Feb 2024", "29/02/2024"),
            ("5 May nineteen hundred and seven", "05/05/1907"),
        ],
        &[
            "",
            "yesterday",
            "31/02/1985",
            "29 Feb 2023",
            "3 March 2085",
            "3 March 1885",
            "March 1985",
            "13/13/1985",
            "3 March",
        ],
    );
}

#[test]
fn future_dates_are_allowed_without_the_rule_and_explained_with_it() {
    let rules = Rules {
        not_future: true,
        ..Rules::default()
    };
    assert_eq!(
        check(T::Date, &rules, "3 March 2085"),
        Err("That date is in the future.".into())
    );
    assert_eq!(
        check(T::Date, &Rules::default(), "3 March 2085"),
        Ok("03/03/2085".into())
    );
}

#[test]
fn age_boundaries() {
    let adult = Rules {
        min_age: Some(18),
        max_age: Some(120),
        ..Rules::default()
    };
    assert!(check(T::Date, &adult, "21/12/2008").is_ok());
    assert!(check(T::Date, &adult, "22/12/2008").is_err());
}

#[test]
fn numbers() {
    let r = Rules::default();
    table(
        T::Phone,
        &r,
        &[
            ("0412345678", "0412 345 678"),
            ("+61 412 345 678", "0412 345 678"),
            (
                "oh four one two triple three double seven eight",
                "0412 333 778",
            ),
            ("(02) 9123 4567", "(02) 9123 4567"),
        ],
        &[
            "041234567",
            "04123456789",
            "0112345678",
            "twelve",
            "0412 345 67x",
            "",
        ],
    );
    table(
        T::Postcode,
        &r,
        &[("2000", "2000"), ("oh eight double zero", "0800")],
        &["200", "20000", "two"],
    );
    // 2123 4567: weighted sum 170, so the check digit is 0.
    table(
        T::Medicare,
        &r,
        &[
            ("2123 45670 1", "2123 45670 1"),
            (
                "two one two three four five six seven zero one",
                "2123 45670 1",
            ),
        ],
        &[
            "2123456711",
            "1123456701",
            "7123456701",
            "212345670",
            "21234567011",
            "2123456700",
        ],
    );
    table(
        T::MedicareIrn,
        &r,
        &[("1", "1"), ("two", "2")],
        &["0", "12", "x"],
    );
}

#[test]
fn words() {
    let r = Rules::default();
    table(
        T::Email,
        &r,
        &[
            ("Jane.Citizen@Example.com", "jane.citizen@example.com"),
            (
                "jane dot citizen at example dot com dot au",
                "jane.citizen@example.com.au",
            ),
        ],
        &[
            "jane",
            "jane@",
            "@example.com",
            "jane@example",
            "a@b@c.com",
            "jane@.com",
            "jane@example..com",
        ],
    );
    table(
        T::State,
        &r,
        &[("nsw", "NSW"), ("New South Wales", "NSW"), ("Vic.", "VIC")],
        &["California", ""],
    );
    table(
        T::YesNo,
        &r,
        &[("Yep", "Yes"), ("no thanks", "No"), ("yes I do", "Yes")],
        &["maybe", "yes and no", ""],
    );
    let short = Rules {
        max_length: Some(5),
        ..Rules::default()
    };
    table(
        T::Text,
        &short,
        &[("  a   b ", "a b"), ("José", "José")],
        &["", "   ", "abcdef"],
    );
}

#[test]
fn choices() {
    let sex = Rules {
        options: ["Male", "Female", "Prefer not to say"]
            .map(String::from)
            .to_vec(),
        ..Rules::default()
    };
    table(
        T::Choice,
        &sex,
        &[
            ("female", "Female"),
            ("I'm male", "Male"),
            ("femal", "Female"),
            ("prefer not to say", "Prefer not to say"),
        ],
        &["not male", "male or female", "blue", ""],
    );
    let states = Rules {
        options: ["NSW", "VIC", "SA"].map(String::from).to_vec(),
        ..Rules::default()
    };
    table(
        T::Choice,
        &states,
        &[("New South Wales", "NSW"), ("vic", "VIC")],
        &["Queensland"],
    );
}
