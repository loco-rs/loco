//! `validations/numericality_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[];

#[tokio::test]
async fn validations__numericality_validation__test_on_abstract_class() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `numericality: { equal_to: 10_000_000.12 }` over the typed decimal is the `range` bound. A model does not
    // inherit from another, so the rule stands on the model itself; that it comes from an abstract parent is
    // not checked (D6283).
    let subject = BalancedNumeric::new().set(
        BalancedNumeric::bank_balance,
        Decimal::new(1_000_000_012, 2),
    );
    check("L81", &subject.validate().is_ok());
}

// The rows that were `na(R04)` (unit XN, D3302): a float is cast by the column's precision and
// scale on assignment, so the bound is compared with the cast value, not the raw float.
mod casted {
    use loco_orm::types::cast;
    use loco_orm_conformance::ar::assoc::xn::*;
    use loco_orm_conformance::prelude::*;

    #[tokio::test]
    async fn validations__numericality_validation__test_column_with_precision() {
        let _cx = Cx::new(&[]).await;
        let subject = XnPrecision10::new().set(
            XnPrecision10::unscaled_bank_balance,
            loco_orm::validate::DecimalInput::from(10_000_000.121_f64),
        );
        check("L20", &subject.validate().is_ok());
    }

    #[tokio::test]
    async fn validations__numericality_validation__test_column_with_precision_higher_than_double_fig(
    ) {
        let _cx = Cx::new(&[]).await;
        let subject = XnPrecision20::new().set(
            XnPrecision20::decimal_number_big_precision,
            loco_orm::validate::DecimalInput::from(10_000_000.3_f64),
        );
        check("L30", &subject.validate().is_ok());
    }

    #[tokio::test]
    async fn validations__numericality_validation__test_column_with_scale() {
        let _cx = Cx::new(&[]).await;
        let subject = XnScale2::new().set(
            XnScale2::bank_balance,
            loco_orm::validate::DecimalInput::from(10.001_f64),
        );
        check("L40", &subject.validate().is_err());
    }

    #[tokio::test]
    async fn validations__numericality_validation__test_no_column_precision() {
        let _cx = Cx::new(&[]).await;
        let subject = XnNoPrecision::new().set(
            XnNoPrecision::decimal_number,
            loco_orm::validate::DecimalInput::from(1_000_000_000.123_454_5_f64),
        );
        check("L50", &subject.validate().is_ok());
    }

    #[tokio::test]
    async fn validations__numericality_validation__test_allow_nil_works_for_casted_value() {
        let _cx = Cx::new(&[]).await;
        // `bank_balance: ""` casts to nil, which `allow_nil` lets through.
        let subject = XnAllowNil::new().set(XnAllowNil::bank_balance, cast::decimal(""));
        check("L173", &subject.validate().is_ok());
    }
}

/// `alias_attribute :new_bank_balance, :bank_balance; validates_numericality_of(:new_bank_balance)`. (Rails'
/// test gives a bound under a name that is no option, so only "is a number" is asked.)
#[model(
    table_name = "numeric_data",
    alias_attribute(new_bank_balance = "bank_balance")
)]
pub struct AliasedBalance {
    pub id: Id<AliasedBalance>,
    #[validate(numericality)]
    pub bank_balance: Option<Decimal>,
}

#[tokio::test]
async fn validations__numericality_validation__test_aliased_attribute() {
    use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
    // A decimal column takes a text through `DecimalInput`, which casts "abcd" to 0 before the rule looks at it.
    if known_gap(OracleDialect::Sqlite, "decimal-text-not-a-number")
        || known_gap(OracleDialect::Postgres, "decimal-text-not-a-number")
    {
        return;
    }
    let _cx = Cx::new(FIXTURES).await;
    let subject = AliasedBalance::new().set(
        AliasedBalance::new_bank_balance,
        loco_orm::validate::DecimalInput::from("abcd"),
    );
    check_held("L165", &["refute_predicate"], subject.validate().is_err());
}
