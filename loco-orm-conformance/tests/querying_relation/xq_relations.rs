//! `relations_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3625).
use chrono::NaiveDateTime;
use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::Relation;

/// `accounts`, with the 64-character column Rails' schema has.
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[column(name = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    pub long_named: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(Account);

/// `accounts` on PostgreSQL, which cuts the long column to 63 characters.
#[model(table_name = "accounts")]
pub struct PgAccount {
    pub id: Id<PgAccount>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[column(name = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    pub long_named: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(PgAccount);
use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
use loco_orm_conformance::prelude::*;

fn open() -> Query<Account> {
    Account::query().filter(Account::firm_name.eq("37signals"))
}

fn open_pg() -> Query<PgAccount> {
    PgAccount::query().filter(PgAccount::firm_name.eq("37signals"))
}

#[tokio::test]
async fn relations__test_relation_with_private_kernel_method() {
    let cx = Cx::new(&["accounts", "topics"]).await;
    let tx = cx.tx().await;
    // `class SubAccount < Account` over a table without a `type` column reads the same rows as
    // accounts, through the same scopes.
    // `scope :available, -> { open }` is the scope `open` again.
    if loco_orm_conformance::oracle::Dialect::current()
        == loco_orm_conformance::oracle::Dialect::Postgres
    {
        let rows = open_pg().all().on(&tx).await.unwrap();
        check("L2419", &Relation("Account", rows));
        let rows = open_pg().all().on(&tx).await.unwrap();
        check("L2420", &Relation("Account", rows));
        for key in ["L2423", "L2424"] {
            let rows = open_pg().all().on(&tx).await.unwrap();
            check(key, &Relation("SubAccount", rows));
        }
    } else {
        let rows = open().all().on(&tx).await.unwrap();
        check("L2419", &Relation("Account", rows));
        let rows = open().all().on(&tx).await.unwrap();
        check("L2420", &Relation("Account", rows));
        for key in ["L2423", "L2424"] {
            let rows = open().all().on(&tx).await.unwrap();
            check(key, &Relation("SubAccount", rows));
        }
    }
    // `has_many :open_replies, -> { open }`, with `def self.open = approved` on `Reply`.
    let first = Topic::find(1).on(&tx).await.unwrap();
    let replies = first.related(Topic::replies);
    let open = replies.filter(Reply::approved.eq(true)).all().on(&tx).await;
    check("L2426", &Relation("Reply", open.unwrap()));
}

/// `test "#{method} with blank value"`, once per method that takes a list: a blank string adds nothing to the query.
/// Relations and columns are typed, so `includes`, `eager_load`, `preload`, `left_outer_joins`, `references` and
/// `unscope` take no string; the other methods take a raw text.
#[tokio::test]
async fn relations__test_method_with_blank_value() {
    use loco_orm::sql::raw_expr;
    let cx = Cx::new(&["accounts"]).await;
    let dialect = cx.db().dialect();
    let plain = Topic::query().to_sql(dialect).unwrap();
    let blank = || raw_expr::<i64>("");
    let nothing_added = [
        Topic::query().annotate("").to_sql(dialect),
        Topic::query().group_records(blank()).to_sql(dialect),
        Topic::query().joins_sql("").to_sql(dialect),
        Topic::query().optimizer_hints("").to_sql(dialect),
        Topic::query().order(blank()).to_sql(dialect),
        Topic::query().narrow_select(blank()).to_sql(dialect),
    ];
    // Rails has a test for each method, all with this one assertion.
    let nothing_added = nothing_added.into_iter().all(|sql| sql.unwrap() == plain);
    check_held("L2513", &["assert_empty"], nothing_added);
}
