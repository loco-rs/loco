//! `validations/numericality_validation_test.rb`.

use loco_orm::error::{ErrorKey, ValidationErrors};
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::validate::{Number, Numeric};
use loco_orm::Decimal;
use loco_orm_conformance::prelude::*;

type Checked = Result<(), ValidationErrors>;

/// `t.errors[column]`.
fn on<C: ErrorKey>(r: &Checked, column: C) -> Vec<&str> {
    r.as_ref()
        .err()
        .map(|e| e.on(column).to_vec())
        .unwrap_or_default()
}

/// A value of `approved`. Rails' attribute holds any object; here each kind of value has a struct
/// whose field has its type.
#[derive(Clone)]
enum Value {
    Nil,
    Text(&'static str),
    Int(i64),
    Float(f64),
    Dec(Decimal),
}
use Value::{Dec, Float, Int, Nil, Text};

const BLANK: &[Value] = &[Text(""), Text(" "), Text(" \t \r \n")];
const FLOAT_STRINGS: &[Value] = &[
    Text("0.0"),
    Text("+0.0"),
    Text("-0.0"),
    Text("10.0"),
    Text("10.5"),
    Text("-10.5"),
    Text("-0.0001"),
    Text("-090.1"),
    Text("90.1e1"),
    Text("-90.1e5"),
    Text("-90.1e-5"),
    Text("90e-5"),
];
const INTEGER_STRINGS: &[Value] = &[
    Text("0"),
    Text("+0"),
    Text("-0"),
    Text("10"),
    Text("+10"),
    Text("-10"),
    Text("0090"),
    Text("-090"),
];
const NUMERIC_FLOATS: &[Value] = &[
    Float(0.0),
    Float(10.0),
    Float(10.5),
    Float(-10.5),
    Float(-0.0001),
];
const NUMERIC_INTEGERS: &[Value] = &[Int(0), Int(10), Int(-10)];
const JUNK: &[Value] = &[
    Text("not a number"),
    Text("42 not a number"),
    Text("0xdeadbeef"),
    Text("-0xdeadbeef"),
    Text("+0xdeadbeef"),
    Text("0xinvalidhex"),
    Text("0Xdeadbeef"),
    Text("00-1"),
    Text("--3"),
    Text("+-3"),
    Text("+3-1"),
    Text("-+019.0"),
    Text("12.12.13.12"),
    Text("123\nnot a number"),
];
const INFINITY: &[Value] = &[Float(f64::INFINITY)];

fn floats() -> Vec<Value> {
    [NUMERIC_FLOATS, FLOAT_STRINGS].concat()
}
fn integers() -> Vec<Value> {
    [NUMERIC_INTEGERS, INTEGER_STRINGS].concat()
}
fn dec(text: &str) -> Value {
    Dec(decimal(text))
}
fn decimal(text: &str) -> Decimal {
    text.parse().unwrap()
}
/// Rails' 30 digits; the last one is a zero, which a `Decimal` has no room for.
fn bigdecimal() -> Vec<Value> {
    vec![dec("12345678901234567890.123456789")]
}

/// Rails adds the rule to `Topic` in the test and clears it afterwards; here each set of rules is a
/// module of its own. `check(value)` is `Topic.new(approved: value).valid?`.
macro_rules! topic {
    ($name:ident, $($rules:tt)*) => {
        mod $name {
            use super::*;
            #[model(primary_key = none)]
            pub struct TextTopic {
                #[validate($($rules)*)]
                pub approved: Option<String>,
            }
            #[model(primary_key = none)]
            pub struct IntTopic {
                #[validate($($rules)*)]
                pub approved: Option<i64>,
            }
            #[model(primary_key = none)]
            pub struct FloatTopic {
                #[validate($($rules)*)]
                pub approved: Option<f64>,
            }
            #[model(primary_key = none)]
            pub struct DecimalTopic {
                #[validate($($rules)*)]
                pub approved: Option<Decimal>,
            }
            pub fn check(value: &Value) -> Checked {
                match value {
                    Nil => TextTopic::new().validate(),
                    Text(v) => TextTopic::new().set(TextTopic::approved, *v).validate(),
                    Int(v) => IntTopic::new().set(IntTopic::approved, *v).validate(),
                    Float(v) => FloatTopic::new().set(FloatTopic::approved, *v).validate(),
                    Dec(v) => DecimalTopic::new().set(DecimalTopic::approved, *v).validate(),
                }
            }
        }
    };
}

fn approved(t: &Checked) -> Vec<&str> {
    let Err(errors) = t else { return Vec::new() };
    let on = errors.iter().filter(|(name, _)| *name == "approved");
    on.map(|(_, message)| message).collect()
}

/// `assert_invalid_values(values)`.
fn assert_invalid_values(topic: fn(&Value) -> Checked, values: &[Value]) {
    for value in values {
        let t = topic(value);
        check_errors("L354", &t);
        check("L354", &t.is_err());
        check("L355", &!approved(&t).is_empty());
    }
}

/// `assert_invalid_values(values, error)`, which also compares the first message.
fn assert_invalid_values_with_error(topic: fn(&Value) -> Checked, values: &[Value]) {
    for value in values {
        assert_invalid_values(topic, std::slice::from_ref(value));
        check("L356", &approved(&topic(value)).first());
    }
}

/// `assert_valid_values(values)`.
fn assert_valid_values(topic: fn(&Value) -> Checked, values: &[Value]) {
    for value in values {
        let t = topic(value);
        check_errors("L362", &t);
        check("L362", &t.is_ok());
    }
}

/// The `condition_is_false` and `allow_only_integers?` methods of `Topic`.
fn condition_is_false<M: Model>(_topic: &Draft<M>) -> bool {
    false
}
/// The `min_approved` and `max_approved` methods the tests define.
fn five<M: Model>(_topic: &Draft<M>) -> i32 {
    5
}

topic!(any, numericality);

#[tokio::test]
async fn am__validations__numericality_validation__test_default_validates_numericality_of() {
    let _cx = Cx::active_model().await;
    assert_invalid_values(any::check, &[&[Nil], BLANK, JUNK].concat());
    assert_valid_values(
        any::check,
        &[&floats(), &integers(), &bigdecimal(), INFINITY].concat(),
    );
}

topic!(nil_allowed, numericality, allow_nil);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_nil_allowed()
{
    let _cx = Cx::active_model().await;
    assert_invalid_values(nil_allowed::check, &[JUNK, BLANK].concat());
    assert_valid_values(
        nil_allowed::check,
        &[&[Nil][..], &floats(), &integers(), &bigdecimal(), INFINITY].concat(),
    );
}

topic!(blank_allowed, numericality, allow_blank);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_blank_allowed(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(blank_allowed::check, JUNK);
    assert_valid_values(
        blank_allowed::check,
        &[
            &[Nil],
            BLANK,
            &floats(),
            &integers(),
            &bigdecimal(),
            INFINITY,
        ]
        .concat(),
    );
}

topic!(integer_only, numericality(only_integer));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_integer_only(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        integer_only::check,
        &[&[Nil], BLANK, JUNK, &floats(), &bigdecimal(), INFINITY].concat(),
    );
    assert_valid_values(integer_only::check, &integers());
}

topic!(
    integer_only_and_nil_allowed,
    numericality(only_integer),
    allow_nil
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_integer_only_and_nil_allowed(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        integer_only_and_nil_allowed::check,
        &[JUNK, BLANK, &floats(), &bigdecimal(), INFINITY].concat(),
    );
    assert_valid_values(
        integer_only_and_nil_allowed::check,
        &[&[Nil][..], &integers()].concat(),
    );
}

topic!(
    integer_only_and_symbol_as_value,
    numericality(only_integer = condition_is_false)
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_integer_only_and_symbol_as_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        integer_only_and_symbol_as_value::check,
        &[&[Nil], BLANK, JUNK].concat(),
    );
    assert_valid_values(
        integer_only_and_symbol_as_value::check,
        &[&floats(), &integers(), &bigdecimal(), INFINITY].concat(),
    );
}

topic!(
    integer_only_and_proc_as_value,
    numericality(only_integer = |topic| condition_is_false(topic))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_integer_only_and_proc_as_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        integer_only_and_proc_as_value::check,
        &[&[Nil], BLANK, JUNK].concat(),
    );
    assert_valid_values(
        integer_only_and_proc_as_value::check,
        &[&floats(), &integers(), &bigdecimal(), INFINITY].concat(),
    );
}

topic!(
    integer_only_and_lambda_as_value,
    numericality(only_integer = || false)
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_integer_only_and_lambda_as_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        integer_only_and_lambda_as_value::check,
        &[&[Nil], BLANK, JUNK].concat(),
    );
    assert_valid_values(
        integer_only_and_lambda_as_value::check,
        &[&floats(), &integers(), &bigdecimal(), INFINITY].concat(),
    );
}

topic!(numeric_only, numericality(only_numeric));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_numeric_only(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        numeric_only::check,
        &[&[Nil], BLANK, JUNK, FLOAT_STRINGS, INTEGER_STRINGS].concat(),
    );
    assert_valid_values(
        numeric_only::check,
        &[NUMERIC_FLOATS, NUMERIC_INTEGERS, &bigdecimal(), INFINITY].concat(),
    );
}

topic!(
    numeric_only_and_nil_allowed,
    numericality(only_numeric),
    allow_nil
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_with_numeric_only_and_nil_allowed(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        numeric_only_and_nil_allowed::check,
        &[JUNK, BLANK, FLOAT_STRINGS, INTEGER_STRINGS].concat(),
    );
    assert_valid_values(
        numeric_only_and_nil_allowed::check,
        &[
            &[Nil],
            NUMERIC_FLOATS,
            NUMERIC_INTEGERS,
            &bigdecimal(),
            INFINITY,
        ]
        .concat(),
    );
}

topic!(greater_than, numericality(greater_than = 10));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(greater_than::check, &[Int(-10), Int(10)]);
    assert_valid_values(greater_than::check, &[Int(11)]);
}

topic!(
    greater_than_decimal,
    numericality(greater_than = decimal("97.18"))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_using_differing_numeric_types(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        greater_than_decimal::check,
        &[Float(-97.18), dec("97.18"), dec("-97.18")],
    );
    assert_valid_values(
        greater_than_decimal::check,
        &[Float(97.19), Int(98), dec("98"), dec("97.19")],
    );
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        greater_than::check,
        &[Text("-10"), Text("9"), Text("9.9"), Text("10")],
    );
    assert_valid_values(greater_than::check, &[Text("10.1"), Text("11")]);
}

topic!(
    greater_than_or_equal,
    numericality(greater_than_or_equal_to = 10)
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_or_equal(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(greater_than_or_equal::check, &[Int(-9), Int(9)]);
    assert_valid_values(greater_than_or_equal::check, &[Int(10)]);
}

topic!(
    greater_than_or_equal_decimal,
    numericality(greater_than_or_equal_to = decimal("97.18"))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_or_equal_using_differing_numeric_types(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        greater_than_or_equal_decimal::check,
        &[
            Float(-97.18),
            Float(97.17),
            Int(97),
            dec("97.17"),
            dec("-97.18"),
        ],
    );
    assert_valid_values(
        greater_than_or_equal_decimal::check,
        &[Float(97.18), Int(98), dec("97.19")],
    );
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_or_equal_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        greater_than_or_equal::check,
        &[Text("-10"), Text("9"), Text("9.9")],
    );
    assert_valid_values(
        greater_than_or_equal::check,
        &[Text("10"), Text("10.1"), Text("11")],
    );
}

topic!(equal_to, numericality(equal_to = 10));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_equal_to() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(equal_to::check, &[&[Int(-10), Int(11)], INFINITY].concat());
    assert_valid_values(equal_to::check, &[Int(10)]);
}

topic!(equal_to_decimal, numericality(equal_to = decimal("97.18")));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_equal_to_using_differing_numeric_types(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(equal_to_decimal::check, &[Float(-97.18)]);
    assert_valid_values(equal_to_decimal::check, &[dec("97.18")]);
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_equal_to_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        equal_to::check,
        &[
            Text("-10"),
            Text("9"),
            Text("9.9"),
            Text("10.1"),
            Text("11"),
        ],
    );
    assert_valid_values(equal_to::check, &[Text("10")]);
}

topic!(less_than, numericality(less_than = 10));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(less_than::check, &[Int(10)]);
    assert_valid_values(less_than::check, &[Int(-9), Int(9)]);
}

topic!(
    less_than_decimal,
    numericality(less_than = decimal("97.18"))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than_using_differing_numeric_types(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(less_than_decimal::check, &[Float(97.18), dec("97.18")]);
    assert_valid_values(
        less_than_decimal::check,
        &[
            Float(-97.0),
            Float(97.0),
            Int(-97),
            Int(97),
            dec("-97"),
            dec("97"),
        ],
    );
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(less_than::check, &[Text("10"), Text("10.1"), Text("11")]);
    assert_valid_values(less_than::check, &[Text("-10"), Text("9"), Text("9.9")]);
}

topic!(
    less_than_or_equal_to,
    numericality(less_than_or_equal_to = 10)
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than_or_equal_to(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(less_than_or_equal_to::check, &[Int(11)]);
    assert_valid_values(less_than_or_equal_to::check, &[Int(-10), Int(10)]);
}

topic!(
    less_than_or_equal_to_decimal,
    numericality(less_than_or_equal_to = decimal("97.18"))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than_or_equal_to_using_differing_numeric_types(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        less_than_or_equal_to_decimal::check,
        &[Float(97.19), Int(98)],
    );
    assert_valid_values(
        less_than_or_equal_to_decimal::check,
        &[Float(-97.18), dec("-97.18"), dec("97.18")],
    );
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_less_than_or_equal_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(less_than_or_equal_to::check, &[Text("10.1"), Text("11")]);
    assert_valid_values(
        less_than_or_equal_to::check,
        &[Text("-10"), Text("9"), Text("9.9"), Text("10")],
    );
}

topic!(odd, numericality(odd));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_odd() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(odd::check, &[Int(-2), Int(2)]);
    assert_valid_values(odd::check, &[Int(-1), Int(1)]);
}

topic!(even, numericality(even));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_even() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(even::check, &[Int(-1), Int(1)]);
    assert_valid_values(even::check, &[Int(-2), Int(2)]);
}

topic!(
    greater_than_less_than_and_even,
    numericality(greater_than = 1, less_than = 4, even)
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_greater_than_less_than_and_even(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(
        greater_than_less_than_and_even::check,
        &[Int(1), Int(3), Int(4)],
    );
    assert_valid_values(greater_than_less_than_and_even::check, &[Int(2)]);
}

topic!(other_than, numericality(other_than = 0));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_other_than() {
    let _cx = Cx::active_model().await;
    assert_invalid_values(other_than::check, &[Int(0), Float(0.0)]);
    assert_valid_values(other_than::check, &[Int(-1), Int(42)]);
}

topic!(within, numericality(in_range = 1..=3));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_in() {
    let _cx = Cx::active_model().await;
    assert_invalid_values(within::check, &[Int(0), Int(4)]);
    assert_valid_values(within::check, &[Int(1), Int(2), Int(3)]);
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_other_than_using_string_value(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values(other_than::check, &[Text("0"), Text("0.0")]);
    assert_valid_values(other_than::check, &[Text("-1"), Text("1.1"), Text("42")]);
}

topic!(
    proc,
    numericality(greater_than_or_equal_to = |topic| five(topic))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_proc() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(proc::check, &[Int(3), Int(4)]);
    assert_valid_values(proc::check, &[Int(5), Int(6)]);
}

topic!(lambda, numericality(greater_than_or_equal_to = || 5));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_lambda() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(lambda::check, &[Int(3), Int(4)]);
    assert_valid_values(lambda::check, &[Int(5), Int(6)]);
}

topic!(symbol, numericality(less_than_or_equal_to = five));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_symbol() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(symbol::check, &[Int(6)]);
    assert_valid_values(symbol::check, &[Int(4), Int(5)]);
}

/// `validates_numericality_of :approved, less_than: 4, message: ".."`.
#[model(primary_key = none)]
struct Smaller {
    title: Option<String>,
    #[validate(numericality(less_than = 4, message = "smaller than %{count}"))]
    approved: Option<i64>,
}

/// The rule above, and `greater_than: 4` beside it.
#[model(primary_key = none)]
struct SmallerAndGreater {
    title: Option<String>,
    #[validate(
        numericality(less_than = 4, message = "smaller than %{count}"),
        numericality(greater_than = 4, message = "greater than %{count}")
    )]
    approved: Option<i64>,
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_numeric_message(
) {
    let _cx = Cx::active_model().await;
    let topic = Smaller::new()
        .set(Smaller::title, "numeric test")
        .set(Smaller::approved, 10)
        .validate();
    check_errors("L278", &topic);
    check("L278", &topic.is_err());
    check("L279", &on(&topic, Smaller::approved));

    let topic = SmallerAndGreater::new()
        .set(SmallerAndGreater::title, "numeric test")
        .set(SmallerAndGreater::approved, 1)
        .validate();
    check_errors("L284", &topic);
    check("L284", &topic.is_err());
    check("L285", &on(&topic, SmallerAndGreater::approved));
}

/// `Person.validates_numericality_of :karma, allow_nil: false`.
#[model(primary_key = none)]
struct Person {
    #[validate(numericality, allow_nil = false)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "Pix").validate();
    check_errors("L293", &p);
    check("L293", &p.is_err());
    check("L295", &on(&p, Person::karma));

    let p = Person::new().set(Person::karma, "1234").validate();
    check_errors("L298", &p);
    check("L298", &p.is_ok());
}

/// `validates_numericality_of :price` on the `Topic` whose `price` answers a formatted text.
#[model(primary_key = none)]
struct Priced {
    #[validate(numericality)]
    price: Option<i64>,
}

/// `def price; number_to_currency @price; end`.
fn price(topic: &loco_orm::Build<Priced>) -> Option<String> {
    topic.attribute(Priced::price).map(|p| format!("${p}.00"))
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_using_value_before_type_cast_if_possible(
) {
    // A field's reader cannot be overridden: `price` is a function beside the model, which the rule could
    // not read by mistake.
    let _cx = Cx::active_model().await;
    let topic = Priced::new().set(Priced::price, 50);
    check("L308", &price(&topic));
    // The rule reads the value set, not what the method of the model shows.
    check("L309", &topic.attribute(Priced::price));
    let topic = topic.validate();
    check_errors("L310", &topic);
    check("L310", &topic.is_ok());
}

const BASE: i64 = 10_000_000_000_000_000;

topic!(exponent, numericality(less_than_or_equal_to = BASE));

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_exponent_number(
) {
    let _cx = Cx::active_model().await;
    let topic = exponent::check(&Text("10000000000000001"));
    check_errors("L319", &topic);
    check("L319", &topic.is_err());
}

/// `Class.new { def to_f; 123.54; end }`.
#[derive(Clone, Debug, PartialEq)]
struct ActingAsNumeric;
impl Numeric for ActingAsNumeric {
    fn number(&self) -> Option<Number> {
        Some(123.54.into())
    }
}
/// The attribute type that lets a field hold one.
struct ActingType;
impl AttributeType for ActingType {
    type Value = ActingAsNumeric;
    type Db = f64;
    fn cast(_input: AttributeInput) -> loco_orm::Result<Option<ActingAsNumeric>> {
        Ok(Some(ActingAsNumeric))
    }
    fn deserialize(_db: f64) -> ActingAsNumeric {
        ActingAsNumeric
    }
    fn serialize(_value: &ActingAsNumeric) -> f64 {
        123.54
    }
}

/// `validates_numericality_of :price`.
#[model(primary_key = none)]
struct ActingPrice {
    #[validate(numericality)]
    price: Option<Attr<ActingType>>,
}

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_with_object_acting_as_numeric(
) {
    let _cx = Cx::active_model().await;
    let topic = ActingPrice::new()
        .set(ActingPrice::price, Attr(ActingAsNumeric))
        .validate();
    check_errors("L332", &topic);
    check("L332", &topic.is_ok());
}

topic!(
    equality_for_float_and_big_decimal,
    numericality(equal_to = decimal("65.6"))
);

#[tokio::test]
async fn am__validations__numericality_validation__test_validates_numericality_equality_for_float_and_big_decimal(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error(
        equality_for_float_and_big_decimal::check,
        &[Float(65.5), dec("65.7")],
    );
    assert_valid_values(
        equality_for_float_and_big_decimal::check,
        &[Float(65.6), dec("65.6")],
    );
}
