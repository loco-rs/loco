use chrono::{Duration, TimeZone};
use rstest::rstest;

use super::*;

fn at(secs: i64) -> String {
    let from = Utc.with_ymd_and_hms(2024, 6, 1, 12, 0, 0).unwrap();
    distance_of_time_in_words(from, from + Duration::seconds(secs), false)
}

fn at_with_seconds(secs: i64) -> String {
    let from = Utc.with_ymd_and_hms(2024, 6, 1, 12, 0, 0).unwrap();
    distance_of_time_in_words(from, from + Duration::seconds(secs), true)
}

// Boundaries from Rails' date_helper_test.rb.
#[rstest]
#[case(0, "less than a minute")]
#[case(29, "less than a minute")]
#[case(30, "1 minute")]
#[case(89, "1 minute")]
#[case(90, "2 minutes")]
#[case(44 * 60 + 29, "44 minutes")]
#[case(44 * 60 + 30, "about 1 hour")]
#[case(89 * 60 + 29, "about 1 hour")]
#[case(89 * 60 + 30, "about 2 hours")]
#[case(23 * 3600 + 59 * 60 + 29, "about 24 hours")]
#[case(23 * 3600 + 59 * 60 + 30, "1 day")]
#[case(41 * 3600 + 59 * 60 + 29, "1 day")]
#[case(41 * 3600 + 59 * 60 + 30, "2 days")]
#[case(2 * 86_400 + 12 * 3600, "3 days")]
#[case(29 * 86_400 + 23 * 3600 + 59 * 60 + 29, "30 days")]
#[case(29 * 86_400 + 23 * 3600 + 59 * 60 + 30, "about 1 month")]
#[case(44 * 86_400 + 23 * 3600 + 59 * 60 + 29, "about 1 month")]
#[case(44 * 86_400 + 23 * 3600 + 59 * 60 + 30, "about 2 months")]
#[case(59 * 86_400 + 23 * 3600 + 59 * 60 + 29, "about 2 months")]
#[case(59 * 86_400 + 23 * 3600 + 59 * 60 + 30, "2 months")]
#[case(364 * 86_400, "12 months")]
#[case(365 * 86_400 + 60, "about 1 year")]
#[case(365 * 86_400 + 92 * 86_400, "over 1 year")]
#[case(365 * 86_400 + 274 * 86_400, "almost 2 years")]
#[case(2 * 365 * 86_400 + 2 * 86_400, "about 2 years")]
#[case(10 * 365 * 86_400 + 3 * 86_400, "about 10 years")]
fn distance_matches_rails(#[case] secs: i64, #[case] expected: &str) {
    assert_eq!(at(secs), expected);
    // Order does not matter.
    let from = Utc.with_ymd_and_hms(2024, 6, 1, 12, 0, 0).unwrap();
    assert_eq!(
        distance_of_time_in_words(from + Duration::seconds(secs), from, false),
        expected
    );
}

#[rstest]
#[case(0, "less than 5 seconds")]
#[case(4, "less than 5 seconds")]
#[case(5, "less than 10 seconds")]
#[case(9, "less than 10 seconds")]
#[case(10, "less than 20 seconds")]
#[case(19, "less than 20 seconds")]
#[case(20, "half a minute")]
#[case(39, "half a minute")]
#[case(40, "less than a minute")]
#[case(59, "less than a minute")]
#[case(60, "1 minute")]
#[case(89, "1 minute")]
#[case(90, "2 minutes")]
fn distance_with_seconds(#[case] secs: i64, #[case] expected: &str) {
    assert_eq!(at_with_seconds(secs), expected);
}

#[test]
fn time_ago_uses_now() {
    assert_eq!(
        time_ago_in_words(Utc::now() - Duration::hours(3), false),
        "about 3 hours"
    );
    assert_eq!(
        time_ago_in_words(Utc::now().fixed_offset() - Duration::days(4), false),
        "4 days"
    );
}

#[rstest]
#[case("1", "person", None, "1 person")]
#[case("2", "person", None, "2 people")]
#[case("0", "comment", None, "0 comments")]
#[case("1.0", "comment", None, "1.0 comment")]
#[case("1.5", "comment", None, "1.5 comments")]
#[case("-1", "comment", None, "-1 comments")]
#[case("10", "comment", None, "10 comments")]
#[case("2", "child", None, "2 children")]
#[case("2", "category", None, "2 categories")]
#[case("2", "person", Some("users"), "2 users")]
#[case("1", "person", Some("users"), "1 person")]
fn pluralize_matches_rails(
    #[case] count: &str,
    #[case] singular: &str,
    #[case] plural: Option<&str>,
    #[case] expected: &str,
) {
    assert_eq!(pluralize(count, singular, plural), expected);
}

#[test]
fn pluralize_takes_numbers() {
    for (singular, plural) in [
        ("person", "people"),
        ("salesperson", "salespeople"),
        ("Child", "Children"),
        ("quiz", "quizzes"),
        ("fish", "fish"),
        ("medium", "media"),
        ("alias", "aliases"),
    ] {
        assert_eq!(pluralize_word(singular), plural);
    }
    assert_eq!(pluralize(1, "post", None), "1 post");
    assert_eq!(pluralize(3_u64, "post", None), "3 posts");
}

#[rstest]
#[case(&[], "")]
#[case(&["one"], "one")]
#[case(&["one", "two"], "one and two")]
#[case(&["one", "two", "three"], "one, two, and three")]
#[case(&["a", "b", "c", "d"], "a, b, c, and d")]
fn to_sentence_matches_rails(#[case] words: &[&str], #[case] expected: &str) {
    assert_eq!(to_sentence(words), expected);
}

#[test]
fn to_sentence_custom_connectors() {
    let connectors = SentenceConnectors {
        words_connector: " ",
        two_words_connector: " & ",
        last_word_connector: " or ",
    };
    assert_eq!(to_sentence_with(&["a", "b"], &connectors), "a & b");
    assert_eq!(
        to_sentence_with(&["a", "b", "c", "d"], &connectors),
        "a b c or d"
    );
    assert_eq!(to_sentence(&[String::from("x")]), "x");
}

#[rstest]
#[case(0, "0th")]
#[case(1, "1st")]
#[case(2, "2nd")]
#[case(3, "3rd")]
#[case(4, "4th")]
#[case(11, "11th")]
#[case(12, "12th")]
#[case(13, "13th")]
#[case(21, "21st")]
#[case(102, "102nd")]
#[case(111, "111th")]
#[case(1003, "1003rd")]
#[case(-1, "-1st")]
#[case(-11, "-11th")]
#[case(-22, "-22nd")]
fn ordinalize_matches_rails(#[case] n: i64, #[case] expected: &str) {
    assert_eq!(ordinalize(n), expected);
}

#[rstest]
#[case("12345678", "12,345,678")]
#[case("0", "0")]
#[case("123", "123")]
#[case("123456", "123,456")]
#[case("123456.78", "123,456.78")]
#[case("-123456.78", "-123,456.78")]
#[case("1234567.0001", "1,234,567.0001")]
#[case("abc", "abc")]
#[case("12a3", "12a3")]
#[case("", "")]
fn delimiter_matches_rails(#[case] input: &str, #[case] expected: &str) {
    assert_eq!(number_with_delimiter(input), expected);
}

#[test]
fn delimiter_options() {
    assert_eq!(number_with_delimiter(1_234_567), "1,234,567");
    assert_eq!(
        number_with_delimiter_using(12_345_678, ".", ","),
        "12.345.678"
    );
    assert_eq!(
        number_with_delimiter_using(12_345_678.05, " ", ","),
        "12 345 678,05"
    );
}

// Cases from Rails' number_helper_test.rb.
#[rstest]
#[case(-123.0, "-123")]
#[case(-0.5, "-0.5")]
#[case(0.0, "0")]
#[case(0.5, "0.5")]
#[case(123.0, "123")]
#[case(1234.0, "1.23 Thousand")]
#[case(12345.0, "12.3 Thousand")]
#[case(1_234_567.0, "1.23 Million")]
#[case(1_234_567_890.0, "1.23 Billion")]
#[case(1_234_567_890_123.0, "1.23 Trillion")]
#[case(1_234_567_890_123_456.0, "1.23 Quadrillion")]
#[case(1_234_567_890_123_456_789.0, "1230 Quadrillion")]
#[case(489_939.0, "490 Thousand")]
#[case(489_939_000.0, "490 Million")]
#[case(999_999.0, "1 Million")]
#[case(1000.0, "1 Thousand")]
#[case(1_500_000.0, "1.5 Million")]
#[case(-1_234_567.0, "-1.23 Million")]
fn number_to_human_matches_rails(#[case] n: f64, #[case] expected: &str) {
    assert_eq!(number_to_human(n), expected);
}

#[test]
fn number_to_human_precision() {
    assert_eq!(number_to_human_with(489_939.0, 2, true), "490 Thousand");
    assert_eq!(number_to_human_with(489_939.0, 4, true), "489.9 Thousand");
    assert_eq!(number_to_human_with(1_234_567.0, 1, false), "1.2 Million");
    assert_eq!(number_to_human_with(1_234_567.0, 0, false), "1 Million");
    assert_eq!(number_to_human_with(12.346, 2, false), "12.35");
}

// `precision: 0` used to round to 0 and panic formatting ~2^31 decimals.
#[rstest]
#[case(1_234_567.0, true, "1 Million")]
#[case(1_234_567.0, false, "1 Million")]
#[case(0.4, true, "0")]
#[case(0.0, true, "0")]
#[case(-0.4, true, "0")]
#[case(123.0, true, "123")]
#[case(1500.0, true, "2 Thousand")]
fn number_to_human_precision_zero(
    #[case] n: f64,
    #[case] significant: bool,
    #[case] expected: &str,
) {
    assert_eq!(number_to_human_with(n, 0, significant), expected);
}

// Huge precisions used to panic (over 65535 decimals) or print "NaN".
#[rstest]
#[case(1_234_567.0, true, "1.234567 Million")]
#[case(1_234_567.0, false, "1.234567 Million")]
#[case(0.5, true, "0.5")]
#[case(0.1, false, "0.1")]
#[case(1e-300, false, "0")]
fn number_to_human_large_precision(
    #[case] n: f64,
    #[case] significant: bool,
    #[case] expected: &str,
) {
    for precision in [15, 17, 309, 400, 65_535, 65_536, u32::MAX] {
        assert_eq!(number_to_human_with(n, precision, significant), expected);
    }
}

// The extremes of `f64` print digits that read back as the same number.
#[test]
fn number_to_human_extremes() {
    for precision in [3, 15, 400, u32::MAX] {
        let tiny = number_to_human_with(1e-300, precision, true);
        assert_eq!(tiny.parse::<f64>().ok(), Some(1e-300), "{tiny}");
        let huge = number_to_human_with(f64::MAX, precision, true);
        let digits = huge.strip_suffix(" Quadrillion").expect(&huge);
        assert!(digits.bytes().all(|b| b.is_ascii_digit()), "{huge}");
    }
}
