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
        &[
            ("  a   b ", "a b"),
            ("José", "José"),
            ("a\u{0}\u{202e}b", "a b"),
        ],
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

#[test]
fn spoken_dates() {
    let dob = Rules {
        not_future: true,
        ..Rules::default()
    };
    table(
        T::Date,
        &dob,
        &[
            ("the 3rd of the 3rd 85", "03/03/1985"),
            ("third of the third eighty five", "03/03/1985"),
            ("the twenty first of the twelfth 1999", "21/12/1999"),
            ("oh three oh three nineteen eighty five", "03/03/1985"),
            ("Tuesday 3 March 1985", "03/03/1985"),
            ("I was born on the 3rd of March 1985", "03/03/1985"),
            ("3 March oh five", "03/03/2005"),
            ("3.3.85", "03/03/1985"),
            ("May the fourth nineteen seventy seven", "04/05/1977"),
        ],
        &[
            // No day was given.
            "March nineteen eighty five",
            "March twenty twelve",
            "3/3/0085",
            "1/1/1",
            "3 March ninety nine thousand",
        ],
    );
    // On an expiry date, "27" could mean 2027, so it needs all four digits.
    table(
        T::Date,
        &Rules::default(),
        &[("1/1/85", "01/01/1985")],
        &["1/1/27", "1/1/35"],
    );
}

#[test]
fn spoken_emails() {
    table(
        T::Email,
        &Rules::default(),
        &[
            ("my email is jane at gmail dot com", "jane@gmail.com"),
            ("the email is jane@gmail.com", "jane@gmail.com"),
            ("jane at gmail dot com all lowercase", "jane@gmail.com"),
            (
                "jane full stop citizen at gmail dot com",
                "jane.citizen@gmail.com",
            ),
            ("jane at sign gmail dot com", "jane@gmail.com"),
            ("Jane at gmail dot com.", "jane@gmail.com"),
            ("jane@gmail.com, thanks", "jane@gmail.com"),
            ("j a n e at gmail dot com", "jane@gmail.com"),
            ("jane 85 at gmail dot com", "jane85@gmail.com"),
            ("o\u{2019}brien@example.com", "o'brien@example.com"),
        ],
        &[
            "jane at gmail dot com slash",
            "it is probably jane at gmail dot com",
        ],
    );
}

#[test]
fn spoken_yes_and_no() {
    table(
        T::YesNo,
        &Rules::default(),
        &[
            ("sure", "Yes"),
            ("I do", "Yes"),
            ("that's right", "Yes"),
            ("yes, no problem", "Yes"),
            ("I don't", "No"),
            ("I haven\u{2019}t", "No"),
            ("I don't think so", "No"),
            ("not really", "No"),
            ("definitely not", "No"),
            ("no, I don't", "No"),
            ("never", "No"),
        ],
        &[
            "not sure",
            "I do not know",
            "I don't know",
            "no idea",
            "no worries",
            "yeah nah",
            "I don't have the card here right now",
        ],
    );
}

#[test]
fn choices_are_not_guessed() {
    let list = |options: &[&str]| Rules {
        options: options.iter().map(|o| (*o).to_owned()).collect(),
        ..Rules::default()
    };
    table(
        T::Choice,
        &list(&["Car", "Bus", "Train", "Walk"]),
        &[
            ("I take the train", "Train"),
            ("by bus please", "Bus"),
            ("I walk", "Walk"),
        ],
        &[
            "I haven't got a car",
            "I won't walk",
            "I don't take the bus",
            "I sold my car",
        ],
    );
    table(
        T::Choice,
        &list(&["Employed", "Unemployed", "Student", "Part-time student"]),
        &[
            ("I'm unemployed", "Unemployed"),
            ("un employed", "Unemployed"),
            ("a part time student", "Part-time student"),
        ],
        &["self employed"],
    );
    table(
        T::Choice,
        &list(&["Smoker", "Never smoked"]),
        &[],
        &["non-smoker"],
    );
    table(
        T::Choice,
        &list(&["Yes", "No"]),
        &[("yeah", "Yes"), ("nah", "No"), ("no thanks", "No")],
        &["not sure"],
    );
    table(
        T::Choice,
        &list(&["Male", "Female", "Prefer not to say"]),
        &[("I prefer not to say", "Prefer not to say")],
        &["I'd rather not"],
    );
    table(
        T::Choice,
        &list(&["NSW", "SA", "WA"]),
        &[("I'm in South Australia", "SA"), ("I live in WA", "WA")],
        &["Australia"],
    );
}

#[test]
fn spoken_numbers() {
    let r = Rules::default();
    table(
        T::Phone,
        &r,
        &[
            ("1300 123 456", "1300 123 456"),
            ("13 13 13", "13 13 13"),
            ("+61 (0)412 345 678", "0412 345 678"),
            ("0061 412 345 678", "0412 345 678"),
            ("my number is 0412 345 678", "0412 345 678"),
            (
                "plus six one four one two three four five six seven eight",
                "0412 345 678",
            ),
        ],
        &["0412 345 678 ext 4", "1900 123 456"],
    );
    table(
        T::Postcode,
        &r,
        &[
            ("two thousand", "2000"),
            ("oh eight hundred", "0800"),
            ("postcode 3000", "3000"),
        ],
        &["0000", "eight hundred", "two thousand and ten"],
    );
    table(
        T::MedicareIrn,
        &r,
        &[("number one", "1"), ("IRN 2", "2")],
        &[],
    );
    assert_eq!(
        check(T::Medicare, &r, "2123 45670 1 1"),
        Err(
            "I only need the first ten digits. The last one is your I R N, which is separate."
                .into()
        )
    );
    table(
        T::State,
        &r,
        &[
            ("in Victoria", "VIC"),
            ("the ACT", "ACT"),
            ("Tassie", "TAS"),
            ("New South Wales, Australia", "NSW"),
            ("I live in Western Australia", "WA"),
        ],
        &["Australia", "not Victoria"],
    );
}

#[test]
fn round_two() {
    let list = |options: &[&str]| Rules {
        options: options.iter().map(|o| (*o).to_owned()).collect(),
        ..Rules::default()
    };
    let any = Rules::default();
    table(
        T::Email,
        &any,
        &[
            ("jane dot smith@gmail.com", "jane.smith@gmail.com"),
            ("jane plus tag@gmail.com", "jane+tag@gmail.com"),
            ("it's jane at gmail dot com", "jane@gmail.com"),
            ("sure, it's jane at gmail dot com", "jane@gmail.com"),
            ("jane one two at gmail dot com", "jane12@gmail.com"),
            ("one at example dot com", "one@example.com"),
            ("r o b at example dot c o m", "rob@example.com"),
            ("sure at example dot com", "sure@example.com"),
        ],
        &["jane smith@gmail.com", "jane at channel nine dot com"],
    );
    for (options, good, bad) in [
        (
            &["1 to 5 years", "6 to 10 years", "Over 10 years"][..],
            &[("1 too 5 years", "1 to 5 years")][..],
            &["11 to 15 years"][..],
        ),
        (
            &["Visa 189", "Visa 190", "Visa 491"],
            &[("viza 189", "Visa 189")],
            &["visa 489"],
        ),
        (
            &["Active", "Inactive"],
            &[("in active", "Inactive"), ("I'm active", "Active")],
            &[],
        ),
        (
            &["Mobile", "Immobile"],
            &[("I'm mobile", "Mobile"), ("immobile", "Immobile")],
            &["im mobile"],
        ),
        (
            &["Legal", "Illegal"],
            &[("it is legal", "Legal")],
            &["ill legal"],
        ),
        (
            &["One", "Two", "Three"],
            &[("that one", "One")],
            &["one two"],
        ),
        (
            &["Yes", "No", "Unsure"],
            &[
                ("yep", "Yes"),
                ("nope", "No"),
                ("not sure", "Unsure"),
                ("I don't know", "Unsure"),
            ],
            &["yes no", "no yes", "maybe"],
        ),
        (
            &["Yes please", "No thanks"],
            &[("yes", "Yes please"), ("no", "No thanks")],
            &["yes no"],
        ),
        (
            &["Yes", "No", "Prefer not to say"],
            &[("I prefer not to say", "Prefer not to say")],
            &[],
        ),
        (&["Yes, daily", "Yes, weekly", "No"], &[], &["yes"]),
        (
            &["Yes", "No", "Not applicable"],
            &[
                ("n/a", "Not applicable"),
                ("it's not applicable", "Not applicable"),
                ("it doesn't apply", "Not applicable"),
                ("I don't", "No"),
            ],
            &["yes, not applicable"],
        ),
        (
            &["Yes", "Sometimes", "No"],
            &[("sometimes", "Sometimes"), ("yeah", "Yes")],
            &["yes, sometimes", "sometimes not"],
        ),
    ] {
        table(T::Choice, &list(options), good, bad);
    }
    table(
        T::YesNo,
        &any,
        &[
            ("I have no problem with that", "Yes"),
            ("yes, I understand", "Yes"),
            ("No, not that I recall", "No"),
        ],
        &[
            "I didn't catch that",
            "I don't understand",
            "can't remember",
            "prefer not to say",
            "no can you repeat that",
            "I have no worries",
        ],
    );
    table(
        T::Date,
        &any,
        &[
            (
                "my date of birth is the first of January 1999",
                "01/01/1999",
            ),
            ("DOB 1 Jan 1999 thanks", "01/01/1999"),
            ("Sat 3 May 2025", "03/05/2025"),
        ],
        &[],
    );
    table(
        T::Phone,
        &any,
        &[("0412 345 678 thanks", "0412 345 678")],
        &[],
    );
    table(
        T::Postcode,
        &any,
        &[
            ("NSW 2000", "2000"),
            ("two thousand.", "2000"),
            ("two thousand please", "2000"),
        ],
        &["Sydney"],
    );
    let small = Rules {
        max_length: Some(10),
        ..Rules::default()
    };
    table(
        T::Text,
        &small,
        &[("0412 345 678", "0412345678")],
        &["0412 345 6789", "much too long"],
    );
    // Spoken, it's longer than the box. Written down, it fits.
    table(
        T::Email,
        &small,
        &[("jo at a b dot com", "jo@ab.com")],
        &["jane.citizen@example.com"],
    );
}

#[test]
fn months_and_years() {
    table(
        T::Expiry,
        &Rules::default(),
        &[
            ("05/2030", "05/2030"),
            ("5/2030", "05/2030"),
            ("May 2030", "05/2030"),
            ("may twenty thirty", "05/2030"),
            ("it's 11 2029", "11/2029"),
        ],
        &["13/2099", "0/2030", "May", "2030", "3 May 2030"],
    );
}

#[test]
fn overseas_phones_and_day_first_dates() {
    let r = Rules::default();
    table(
        T::Phone,
        &r,
        &[
            ("+44 7911 123456", "+447911123456"),
            ("0048 22 123 45 67", "+48221234567"),
        ],
        &["+44 123", "+1 2345 6789 0123 4567"],
    );
    let short = check(T::Phone, &r, "041234567").unwrap_err();
    assert!(short.contains("9 digits"), "{short}");
    let american = check(T::Date, &r, "12/25/1985").unwrap_err();
    assert!(american.contains("day first"), "{american}");
}

#[test]
fn card_expiry_with_a_short_year() {
    table(
        T::Expiry,
        &Rules::default(),
        &[("3/27", "03/2027"), ("march 27", "03/2027")],
        &["3/7"],
    );
}
