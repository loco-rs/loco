//! `validations/length_validation_test.rb`.

use loco_orm::error::{ErrorKey, ValidationErrors};
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

type Checked = Result<(), ValidationErrors>;

/// `t.errors[column]`.
fn on<C: ErrorKey>(r: &Checked, column: C) -> Vec<&str> {
    r.as_ref()
        .err()
        .map(|e| e.on(column).to_vec())
        .unwrap_or_default()
}

/// Rails adds the rules to `Topic` in the test and clears them afterwards; here each set of rules is
/// a struct of its own. `check(title)` is `Topic.new(title: title, content: "whatever").valid?`.
macro_rules! topic {
    ($name:ident, $($rules:tt)*) => {
        #[model(primary_key = none)]
        struct $name {
            #[validate($($rules)*)]
            title: Option<String>,
            content: Option<String>,
        }
        impl $name {
            fn check<'a>(title: impl Into<Option<&'a str>>) -> Checked {
                Self::new()
                    .set(Self::title, title.into().map(str::to_owned))
                    .set(Self::content, "whatever")
                    .validate()
            }
        }
    };
}

/// `assert_predicate t, :valid?` at `key`.
fn valid(key: &str, t: &Checked) {
    check_errors(key, t);
    check(key, &t.is_ok());
}

/// `assert_predicate t, :invalid?` at `key`.
fn invalid(key: &str, t: &Checked) {
    check_errors(key, t);
    check(key, &t.is_err());
}

/// The three assertions most tests make on a refused title: `invalid?`, `errors[:title].any?` and the
/// messages, on three lines from `line` on.
fn invalid_title<C: ErrorKey + Copy>(line: u32, t: &Checked, title: C) {
    invalid(&format!("L{line}"), t);
    check(&format!("L{}", line + 1), &!on(t, title).is_empty());
    check(&format!("L{}", line + 2), &on(t, title));
}

// `validates_length_of :title, is: 5, allow_nil: true`.
topic!(IsNil, length(is = 5), allow_nil);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_with_allow_nil() {
    let _cx = Cx::active_model().await;
    invalid("L16", &IsNil::check("ab"));
    invalid("L17", &IsNil::check(""));
    valid("L18", &IsNil::check(None));
    valid("L19", &IsNil::check("abcde"));
}

// `validates_length_of :title, is: 5, allow_blank: true`.
topic!(IsBlank, length(is = 5), allow_blank);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_with_allow_blank() {
    let _cx = Cx::active_model().await;
    invalid("L25", &IsBlank::check("ab"));
    valid("L26", &IsBlank::check(""));
    valid("L27", &IsBlank::check(None));
    valid("L28", &IsBlank::check("abcde"));
}

// `validates_length_of :title, minimum: 5`.
topic!(Minimum, length(minimum = 5));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_minimum() {
    let _cx = Cx::active_model().await;
    valid("L35", &Minimum::check("valid"));
    invalid_title(38, &Minimum::check("not"), Minimum::title);
    invalid_title(43, &Minimum::check(""), Minimum::title);
    invalid_title(48, &Minimum::check(None), Minimum::title);
}

// `validates_length_of :title, maximum: 10`.
topic!(Maximum10, length(maximum = 10));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum_should_allow_nil(
) {
    let _cx = Cx::active_model().await;
    valid("L56", &Maximum10::new().validate());
}

// `validates_length_of :title, minimum: 5, allow_nil: true`.
topic!(MinimumNil, length(minimum = 5), allow_nil);

#[tokio::test]
async fn am__validations__length_validation__test_optionally_validates_length_of_using_minimum() {
    let _cx = Cx::active_model().await;
    valid("L63", &MinimumNil::check("valid"));
    valid("L66", &MinimumNil::check(None));
}

// `validates_length_of :title, maximum: 5`.
topic!(Maximum, length(maximum = 5));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum() {
    let _cx = Cx::active_model().await;
    valid("L73", &Maximum::check("valid"));
    invalid_title(76, &Maximum::check("notvalid"), Maximum::title);
    valid("L81", &Maximum::check(""));
}

// `validates_length_of :title, maximum: 5, allow_nil: true`.
topic!(MaximumNil, length(maximum = 5), allow_nil);

#[tokio::test]
async fn am__validations__length_validation__test_optionally_validates_length_of_using_maximum() {
    let _cx = Cx::active_model().await;
    valid("L88", &MaximumNil::check("valid"));
    valid("L91", &MaximumNil::check(None));
}

/// `validates_length_of :title, :content, within: 3..5`.
#[model(primary_key = none)]
struct Within {
    #[validate(length(within = 3..=5))]
    title: Option<String>,
    #[validate(length(within = 3..=5))]
    content: Option<String>,
}

fn within(title: Option<&str>, content: Option<&str>) -> Checked {
    Within::new()
        .set(Within::title, title.map(str::to_owned))
        .set(Within::content, content.map(str::to_owned))
        .validate()
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_within() {
    let _cx = Cx::active_model().await;
    let t = within(Some("a!"), Some("I'm ooooooooh so very long"));
    invalid("L98", &t);
    check("L99", &on(&t, Within::title));
    check("L100", &on(&t, Within::content));

    let t = within(None, None);
    invalid("L104", &t);
    check("L105", &on(&t, Within::title));
    check("L106", &on(&t, Within::content));

    valid("L110", &within(Some("abe"), Some("mad")));
}

// `validates_length_of :title, within: 4...10`.
topic!(Exclusive, length(within = 4..10));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_within_with_exclusive_range(
) {
    let _cx = Cx::active_model().await;
    valid("L117", &Exclusive::check("9 chars!!"));

    let t = Exclusive::check("Now I'm 10");
    invalid("L120", &t);
    check("L121", &on(&t, Exclusive::title));

    valid("L124", &Exclusive::check("Four"));
}

// One struct per range of the list. Ruby writes an open end as an infinity or leaves it out; Rust
// leaves it out.
topic!(ToTen, length(within = ..=10));
topic!(BelowEleven, length(within = ..11));
topic!(AnyLength, length(within = ..));
topic!(FromTen, length(within = 10..));
topic!(FromTenBelowMax, length(within = 10..usize::MAX));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_within_with_infinite_ranges(
) {
    let _cx = Cx::active_model().await;
    // The check of each struct, with the length it refuses.
    type Check = fn(&str) -> Checked;
    let ranges: [(Check, Option<usize>); 9] = [
        (|t| ToTen::check(t), Some(11)),
        (|t| BelowEleven::check(t), Some(11)),
        (|t| AnyLength::check(t), None),
        (|t| FromTen::check(t), Some(9)),
        (|t| FromTenBelowMax::check(t), Some(9)),
        (|t| FromTen::check(t), Some(9)),
        (|t| ToTen::check(t), Some(11)),
        (|t| BelowEleven::check(t), Some(11)),
        (|t| AnyLength::check(t), None),
    ];
    for (check, refused) in ranges {
        valid("L143", &check(&"a".repeat(10)));
        if let Some(length) = refused {
            invalid("L147", &check(&"a".repeat(length)));
        }
    }
}

/// `validates_length_of :title, :content, within: 3..5, allow_nil: true`.
#[model(primary_key = none)]
struct WithinNil {
    #[validate(length(within = 3..=5), allow_nil)]
    title: Option<String>,
    #[validate(length(within = 3..=5), allow_nil)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__length_validation__test_optionally_validates_length_of_using_within() {
    let _cx = Cx::active_model().await;
    let t = WithinNil::new().set(WithinNil::content, "abcd");
    valid("L156", &t.set(WithinNil::title, "abc").validate());

    let t = WithinNil::new().set(WithinNil::content, "abcd");
    valid("L159", &t.set(WithinNil::title, None::<String>).validate());
}

// `validates_length_of :title, is: 5`.
topic!(Is, length(is = 5));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_is() {
    let _cx = Cx::active_model().await;
    valid("L166", &Is::check("valid"));
    invalid_title(169, &Is::check("notvalid"), Is::title);
    invalid("L174", &Is::check(""));
    invalid("L177", &Is::check(None));
}

#[tokio::test]
async fn am__validations__length_validation__test_optionally_validates_length_of_using_is() {
    let _cx = Cx::active_model().await;
    valid("L184", &IsNil::check("valid"));
    valid("L187", &IsNil::check(None));
}

const BIG_MIN: usize = 1 << 30;
const BIG_MAX: usize = 1 << 32;

#[model(primary_key = none)]
struct Bignum {
    #[validate(
        length(is = BIG_MIN + 5),
        length(within = BIG_MIN..BIG_MAX),
        length(in_range = BIG_MIN..BIG_MAX),
        length(minimum = BIG_MIN),
        length(maximum = BIG_MAX)
    )]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_bignum() {
    let _cx = Cx::active_model().await;
    // Rails only declares the rules; here they also run, and all but `maximum` refuse a short title.
    let declared = Bignum::validators_on(Bignum::title).len() == 5;
    let refused = Bignum::new().set(Bignum::title, "x").validate();
    check_holds("L194", declared && on(&refused, Bignum::title).len() == 4);
}

// `validates_length_of :title, minimum: 5, message: "boo %{count}"`.
topic!(
    MinimumMessage,
    length(minimum = 5, message = "boo %{count}")
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_minimum_with_message(
) {
    let _cx = Cx::active_model().await;
    invalid_title(215, &MinimumMessage::check("uhoh"), MinimumMessage::title);
}

// `validates_length_of :title, minimum: 5, too_short: "hoo %{count}"`.
topic!(
    MinimumShort,
    length(minimum = 5, too_short = "hoo %{count}")
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_minimum_with_too_short(
) {
    let _cx = Cx::active_model().await;
    invalid_title(223, &MinimumShort::check("uhoh"), MinimumShort::title);
}

// `validates_length_of :title, maximum: 5, message: "boo %{count}"`.
topic!(
    MaximumMessage,
    length(maximum = 5, message = "boo %{count}")
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_maximum_with_message(
) {
    let _cx = Cx::active_model().await;
    invalid_title(
        231,
        &MaximumMessage::check("uhohuhoh"),
        MaximumMessage::title,
    );
}

// `validates_length_of :title, in: 10..20, message: "hoo %{count}"`.
topic!(
    InMessage,
    length(in_range = 10..=20, message = "hoo %{count}")
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_in() {
    let _cx = Cx::active_model().await;
    invalid_title(239, &InMessage::check("uhohuhoh"), InMessage::title);
    invalid_title(
        244,
        &InMessage::check("uhohuhohuhohuhohuhohuhohuhohuhoh"),
        InMessage::title,
    );
}

// `validates_length_of :title, maximum: 5, too_long: "hoo %{count}"`.
topic!(MaximumLong, length(maximum = 5, too_long = "hoo %{count}"));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_maximum_with_too_long(
) {
    let _cx = Cx::active_model().await;
    invalid_title(252, &MaximumLong::check("uhohuhoh"), MaximumLong::title);
}

// `validates_length_of :title, minimum: 3, maximum: 5, too_short: "too short", too_long: "too long"`.
topic!(
    Both,
    length(
        minimum = 3,
        maximum = 5,
        too_short = "too short",
        too_long = "too long"
    )
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_both_too_short_and_too_long(
) {
    let _cx = Cx::active_model().await;
    invalid_title(261, &Both::check("a"), Both::title);
    invalid_title(266, &Both::check("aaaaaa"), Both::title);
}

// `validates_length_of :title, is: 5, message: "boo %{count}"`.
topic!(IsMessage, length(is = 5, message = "boo %{count}"));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_is_with_message(
) {
    let _cx = Cx::active_model().await;
    invalid_title(274, &IsMessage::check("uhohuhoh"), IsMessage::title);
}

// `validates_length_of :title, is: 5, wrong_length: "hoo %{count}"`.
topic!(IsWrong, length(is = 5, wrong_length = "hoo %{count}"));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_custom_errors_for_is_with_wrong_length(
) {
    let _cx = Cx::active_model().await;
    invalid_title(282, &IsWrong::check("uhohuhoh"), IsWrong::title);
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_minimum_utf8() {
    let _cx = Cx::active_model().await;
    valid("L291", &Minimum::check("一二三四五"));
    invalid_title(294, &Minimum::check("一二三四"), Minimum::title);
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum_utf8() {
    let _cx = Cx::active_model().await;
    valid("L303", &Maximum::check("一二三四五"));
    invalid_title(306, &Maximum::check("一二34五六"), Maximum::title);
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_within_utf8() {
    let _cx = Cx::active_model().await;
    let t = within(Some("一二"), Some("12三四五六七"));
    invalid("L315", &t);
    check("L316", &on(&t, Within::title));
    check("L317", &on(&t, Within::content));

    valid("L320", &within(Some("一二三"), Some("12三")));
}

// `validates_length_of :title, within: 3..5, allow_nil: true`.
topic!(TitleWithinNil, length(within = 3..=5), allow_nil);

#[tokio::test]
async fn am__validations__length_validation__test_optionally_validates_length_of_using_within_utf8()
{
    let _cx = Cx::active_model().await;
    valid("L327", &TitleWithinNil::check("一二三四五"));
    valid("L330", &TitleWithinNil::check("一二三"));
    valid("L333", &TitleWithinNil::check(None));
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_is_utf8() {
    let _cx = Cx::active_model().await;
    valid("L340", &Is::check("一二345"));
    invalid_title(343, &Is::check("一二345六"), Is::title);
}

/// `validates_length_of :approved, is: 4`.
#[model(primary_key = none)]
struct Approved {
    title: Option<String>,
    #[validate(length(is = 4))]
    approved: Option<i64>,
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_for_integer() {
    let _cx = Cx::active_model().await;
    let topic = |approved: i64| {
        Approved::new()
            .set(Approved::title, "uhohuhoh")
            .set(Approved::approved, approved)
            .validate()
    };
    let t = topic(1);
    invalid("L352", &t);
    check("L353", &!on(&t, Approved::approved).is_empty());

    valid("L356", &topic(1234));
}

/// `Person.validates_length_of :karma, minimum: 5`.
#[model(primary_key = none)]
struct Person {
    #[validate(length(minimum = 5))]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "Pix").validate();
    invalid("L364", &p);
    check("L366", &on(&p, Person::karma));

    valid(
        "L369",
        &Person::new().set(Person::karma, "The Smiths").validate(),
    );
}

// `validates_length_of :title, within: 5..Float::INFINITY`. Rust leaves an infinite end out.
topic!(FiveUp, length(within = 5..));

/// The same with `validates_length_of :author_name, maximum: Float::INFINITY`.
#[model(primary_key = none)]
struct NamedFiveUp {
    #[validate(length(within = 5..))]
    title: Option<String>,
    #[validate(length(maximum = usize::MAX))]
    author_name: Option<String>,
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_for_infinite_maxima() {
    let _cx = Cx::active_model().await;
    let t = FiveUp::check("1234");
    invalid("L378", &t);
    check("L379", &!on(&t, FiveUp::title).is_empty());

    valid("L382", &FiveUp::check("12345"));

    let t = NamedFiveUp::new().set(NamedFiveUp::title, "12345");
    valid("L386", &t.validate());

    let name = "A very long author name that should still be valid.".repeat(100);
    let t = NamedFiveUp::new().set(NamedFiveUp::title, "12345");
    valid("L389", &t.set(NamedFiveUp::author_name, name).validate());
}

// `validates_length_of :title, maximum: 10, allow_nil: false`.
topic!(MaximumNotNil, length(maximum = 10), allow_nil = false);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum_should_not_allow_nil_when_nil_not_allowed(
) {
    let _cx = Cx::active_model().await;
    invalid("L395", &MaximumNotNil::new().validate());
}

// `validates_length_of :title, maximum: 10, allow_blank: false`.
topic!(MaximumNotBlank, length(maximum = 10), allow_blank = false);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum_should_not_allow_nil_and_empty_string_when_blank_not_allowed(
) {
    let _cx = Cx::active_model().await;
    invalid("L401", &MaximumNotBlank::new().validate());
    invalid("L404", &MaximumNotBlank::check(""));
}

// `validates_length_of :title, minimum: 5, maximum: 10`.
topic!(MinimumMaximum, length(minimum = 5, maximum = 10));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_both_minimum_and_maximum_should_not_allow_nil(
) {
    let _cx = Cx::active_model().await;
    invalid("L410", &MinimumMaximum::new().validate());
}

// `validates_length_of :title, minimum: 0`.
topic!(MinimumZero, length(minimum = 0));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_minimum_0_should_not_allow_nil(
) {
    let _cx = Cx::active_model().await;
    invalid("L416", &MinimumZero::new().validate());
    valid("L419", &MinimumZero::check(""));
}

// `validates_length_of :title, is: 0`.
topic!(IsZero, length(is = 0));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_is_0_should_not_allow_nil(
) {
    let _cx = Cx::active_model().await;
    invalid("L425", &IsZero::new().validate());
    valid("L428", &IsZero::check(""));
}

// `validates_length_of :title, is: 5` twice, the second with `if: Proc.new { false }`.
topic!(IsTwice, length(is = 5), length(is = 5, when = || false));

#[tokio::test]
async fn am__validations__length_validation__test_validates_with_diff_in_option() {
    let _cx = Cx::active_model().await;
    valid("L435", &IsTwice::check("david"));
    invalid("L436", &IsTwice::check("david2"));
}

fn five<M: Model>(_topic: &Draft<M>) -> i32 {
    5
}

// `validates_length_of :title, maximum: :five`, a private method of `Topic`.
topic!(MaximumMethod, length(maximum = five));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_symbol_as_maximum() {
    let _cx = Cx::active_model().await;
    valid("L443", &MaximumMethod::check("valid"));
    invalid_title(446, &MaximumMethod::check("notvalid"), MaximumMethod::title);
    valid("L451", &MaximumMethod::check(""));
}

// `validates_length_of :title, maximum: ->(model) { 5 }`.
topic!(MaximumProc, length(maximum = |_| 5));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_proc_as_maximum() {
    let _cx = Cx::active_model().await;
    valid("L458", &MaximumProc::check("valid"));
    invalid_title(461, &MaximumProc::check("notvalid"), MaximumProc::title);
    valid("L466", &MaximumProc::check(""));
}

/// `Topic.define_method(:max_title_length) { 5 }`.
fn max_title_length<M: Model>(_topic: &Draft<M>) -> i32 {
    5
}

// `validates_length_of :title, maximum: Proc.new(&:max_title_length)`.
topic!(
    MaximumModelMethod,
    length(maximum = |t| max_title_length(t))
);

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_proc_as_maximum_with_model_method(
) {
    let _cx = Cx::active_model().await;
    valid("L474", &MaximumModelMethod::check("valid"));
    invalid_title(
        477,
        &MaximumModelMethod::check("notvalid"),
        MaximumModelMethod::title,
    );
    valid("L482", &MaximumModelMethod::check(""));
}

// `validates_length_of :title, maximum: -> { 5 }`.
topic!(MaximumLambda, length(maximum = || 5));

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_lambda_as_maximum() {
    let _cx = Cx::active_model().await;
    valid("L489", &MaximumLambda::check("valid"));
    invalid_title(492, &MaximumLambda::check("notvalid"), MaximumLambda::title);
    valid("L497", &MaximumLambda::check(""));
}
