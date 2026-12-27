//! `validations/i18n_generate_message_validation_test.rb`. `errors.generate_message(:title, :inclusion, ..)` is
//! `Messages::generate_message`: the error's kind carries its `count:`.

use loco_orm::error::ErrorKind;
use loco_orm::messages::Messages;
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct Person {
    title: Option<String>,
}

/// `@person.errors.generate_message(:title, kind, message: message, value: value)`.
fn generate_message(kind: &ErrorKind, message: Option<&str>, value: Option<&str>) -> String {
    Messages::new().generate_message(Person::title, kind, message, value)
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_inclusion_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L15",
        &generate_message(&ErrorKind::Inclusion, None, Some("title")),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_inclusion_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L19",
        &generate_message(
            &ErrorKind::Inclusion,
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_exclusion_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L24",
        &generate_message(&ErrorKind::Exclusion, None, Some("title")),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_exclusion_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L28",
        &generate_message(
            &ErrorKind::Exclusion,
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_invalid_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L33",
        &generate_message(&ErrorKind::Invalid, None, Some("title")),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_invalid_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L37",
        &generate_message(
            &ErrorKind::Invalid,
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_confirmation_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L42",
        &generate_message(
            &ErrorKind::Confirmation {
                attribute: "Title".into(),
            },
            None,
            None,
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_confirmation_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L46",
        &generate_message(
            &ErrorKind::Confirmation {
                attribute: "Title".into(),
            },
            Some("custom message"),
            None,
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_accepted_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check("L51", &generate_message(&ErrorKind::Accepted, None, None));
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_accepted_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L55",
        &generate_message(&ErrorKind::Accepted, Some("custom message"), None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_empty_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check("L60", &generate_message(&ErrorKind::Empty, None, None));
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_empty_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L64",
        &generate_message(&ErrorKind::Empty, Some("custom message"), None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_blank_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check("L69", &generate_message(&ErrorKind::Blank, None, None));
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_blank_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L73",
        &generate_message(&ErrorKind::Blank, Some("custom message"), None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_long_with_default_message_plural(
) {
    let _cx = Cx::active_model().await;
    check(
        "L78",
        &generate_message(&ErrorKind::TooLong { count: 10 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_long_with_default_message_singular(
) {
    let _cx = Cx::active_model().await;
    check(
        "L82",
        &generate_message(&ErrorKind::TooLong { count: 1 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_long_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L86",
        &generate_message(
            &ErrorKind::TooLong { count: 10 },
            Some("custom message %{count}"),
            None,
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_short_with_default_message_plural(
) {
    let _cx = Cx::active_model().await;
    check(
        "L91",
        &generate_message(&ErrorKind::TooShort { count: 10 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_short_with_default_message_singular(
) {
    let _cx = Cx::active_model().await;
    check(
        "L95",
        &generate_message(&ErrorKind::TooShort { count: 1 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_too_short_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L99",
        &generate_message(
            &ErrorKind::TooShort { count: 10 },
            Some("custom message %{count}"),
            None,
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_wrong_length_with_default_message_plural(
) {
    let _cx = Cx::active_model().await;
    check(
        "L104",
        &generate_message(&ErrorKind::WrongLength { count: 10 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_wrong_length_with_default_message_singular(
) {
    let _cx = Cx::active_model().await;
    check(
        "L108",
        &generate_message(&ErrorKind::WrongLength { count: 1 }, None, None),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_wrong_length_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L112",
        &generate_message(
            &ErrorKind::WrongLength { count: 10 },
            Some("custom message %{count}"),
            None,
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_not_a_number_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L117",
        &generate_message(&ErrorKind::NotANumber { value: None }, None, Some("title")),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_not_a_number_with_custom_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L121",
        &generate_message(
            &ErrorKind::NotANumber { value: None },
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_greater_than_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L126",
        &generate_message(
            &ErrorKind::GreaterThan {
                count: 10.to_string(),
            },
            None,
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_greater_than_or_equal_to_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L130",
        &generate_message(
            &ErrorKind::GreaterThanOrEqualTo {
                count: 10.to_string(),
            },
            None,
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_equal_to_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L134",
        &generate_message(
            &ErrorKind::EqualTo {
                count: 10.to_string(),
            },
            None,
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_less_than_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L138",
        &generate_message(
            &ErrorKind::LessThan {
                count: 10.to_string(),
            },
            None,
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_less_than_or_equal_to_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L142",
        &generate_message(
            &ErrorKind::LessThanOrEqualTo {
                count: 10.to_string(),
            },
            None,
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_odd_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L146",
        &generate_message(&ErrorKind::Odd, None, Some("title")),
    );
}

#[tokio::test]
async fn am__validations__i18n_generate_message_validation__test_generate_message_even_with_default_message(
) {
    let _cx = Cx::active_model().await;
    check(
        "L150",
        &generate_message(&ErrorKind::Even, None, Some("title")),
    );
}
