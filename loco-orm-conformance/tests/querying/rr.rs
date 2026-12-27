//! Unit RR (D219): the `alias_attribute` rows of `calculations_test.rb` and `relation/where_test.rb`,
//! and the virtual-attribute rows of `relation/select_test.rb` / `relation_test.rb`.
//!
//! `alias_attribute :available_credit, :credit_limit` is a second const of the column
//! (`AliasedAccount::available_credit`, guide §68): the SQL names the real column.
use loco_orm_conformance::ar::assoc::q3::{AliasedAccount, AliasedTopic};
use loco_orm_conformance::ar::ms::MsCompany;
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::prelude::*;

/// `EnsureRoundTripTypeCasting`: `cast` turns "value from user" into "cast value", `serialize`
/// writes "type cast for database", `deserialize` reads it back as "type cast from database"; any
/// other value raises (a panic here, an error in `load`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundTripValue(pub String);

impl RoundTripValue {
    fn cast(value: &str) -> Self {
        match value {
            "value from user" => Self("cast value".to_owned()),
            other => panic!("cast of {other:?}"),
        }
    }
}

pub struct RoundTrip;

impl Codec for RoundTrip {
    type Value = RoundTripValue;
    // `attribute :body, EnsureRoundTripTypeCasting.new` is a plain attribute type, not `serialize`:
    // a value equal to `load(nil)` is not written as NULL.
    const NULL_FOR_DEFAULT: bool = false;
    fn dump(value: &RoundTripValue) -> Option<String> {
        match value.0.as_str() {
            "cast value" => Some("type cast for database".to_owned()),
            other => panic!("serialize of {other:?}"),
        }
    }
    fn load(text: Option<&str>) -> Result<RoundTripValue, String> {
        match text {
            Some("type cast for database") => {
                Ok(RoundTripValue("type cast from database".to_owned()))
            }
            other => Err(format!("deserialize of {other:?}")),
        }
    }
}

/// `attribute :body, EnsureRoundTripTypeCasting.new` over `posts`.
#[model(table_name = "posts")]
pub struct UpdateAllTestModel {
    pub id: Id<UpdateAllTestModel>,
    pub body: Option<Coded<RoundTrip>>,
    #[column(name = "type")]
    pub type_: Option<String>,
}

const ACCOUNTS: &[&str] = &["companies", "accounts", "topics"];

#[tokio::test]
async fn calculations__test_should_resolve_aliased_attributes() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Account.sum(:available_credit)`
    let total = AliasedAccount::query()
        .sum(AliasedAccount::available_credit)
        .on(&tx)
        .await;
    check("L91", &total);
}

#[tokio::test]
async fn calculations__test_count_with_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Account.count(:available_credit)`: the rows whose `credit_limit` is not NULL.
    let counted = AliasedAccount::query()
        .select(count_of(AliasedAccount::available_credit))
        .one()
        .on(&tx)
        .await;
    check("L719", &counted);
}

#[tokio::test]
async fn calculations__test_pluck_on_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Topic.order(:id).pluck(:heading).first`
    let first = AliasedTopic::query()
        .order(AliasedTopic::id)
        .select(AliasedTopic::heading)
        .first()
        .on(&tx)
        .await;
    check("L1007", &first);
}

#[tokio::test]
async fn relation__where__test_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Topic.where(heading: ..)` and `Topic.where(title: ..)`: the same statement.
    let by_alias = AliasedTopic::filter(AliasedTopic::heading.eq("The First Topic"));
    let by_column = AliasedTopic::filter(AliasedTopic::title.eq("The First Topic"));
    check("L370#0", &by_alias.to_sql_inline(tx.dialect()));
    check("L370#0", &by_column.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    let companies = MsCompany::query()
        .order(MsCompany::id.asc())
        .limit(3)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `assert_queries_count(0) { companies.pluck(:new_name) }`
    let (names, sql) = capture(async { companies.pluck(MsCompany::new_name) }).await;
    check("L1414/0:assert_equal", &names.unwrap());
    check("L1414/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    let companies = MsCompany::query()
        .order(MsCompany::id.asc())
        .limit(3)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `assert_no_queries { companies.pick(:new_name) }`
    let (name, sql) = capture(async { companies.pick(MsCompany::new_name) }).await;
    check("L1471/0:assert_equal", &name.unwrap());
    check("L1471/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn relation__test_update_all_goes_through_normal_type_casting() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `UpdateAllTestModel.update_all(body: "value from user", type: nil)`, then
    // `UpdateAllTestModel.first.body`: the value goes through `cast` ("cast value"), `serialize`
    // ("type cast for database") on the way in and `deserialize` on the way out. An assignment is typed, so the
    // test makes the cast that Rails' `update_all` makes.
    UpdateAllTestModel::query()
        .all_rows()
        .change()
        .set(
            UpdateAllTestModel::body,
            Coded::<RoundTrip>(RoundTripValue::cast("value from user")),
        )
        .set(UpdateAllTestModel::type_, None::<String>)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let first = UpdateAllTestModel::query()
        .order(UpdateAllTestModel::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let body = first.body.map(|b| b.0 .0);
    check("L446", &body);
}

#[tokio::test]
async fn relations__test_find_with_readonly_option() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    // `Developer.all.each { |d| assert_not d.readonly? }`
    let plain = Developer::query()
        .order(Developer::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (at, developer) in plain.iter().enumerate() {
        check(&format!("L618#{at}"), &developer.readonly_p());
    }
    // `Developer.all.readonly.each { |d| assert_predicate d, :readonly? }`
    let frozen = Developer::query()
        .order(Developer::id)
        .readonly()
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (at, developer) in frozen.iter().enumerate() {
        check(&format!("L619#{at}"), &developer.readonly_p());
    }
}
