//! `relations_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3625).
use chrono::NaiveDateTime;
use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::Relation;

/// `Account` and `SubAccount < Account` over `accounts`, a table with no `type` column, so both read every row.
/// `$long` is the 64-character column of Rails' schema, which PostgreSQL cuts to 63.
macro_rules! accounts {
    ($($name:ident = $long:literal),+) => {$(
        #[model(table_name = "accounts")]
        pub struct $name {
            pub id: Id<$name>,
            pub firm_id: Option<i64>,
            pub firm_name: Option<String>,
            pub credit_limit: Option<i32>,
            pub status: Option<String>,
            #[column(name = $long)]
            pub long_named: Option<i32>,
            #[timestamp(none)]
            pub updated_at: Option<NaiveDateTime>,
        }
        loco_orm_conformance::ser_model!($name);

        #[scopes]
        impl $name {
            /// `scope :open, -> { where("firm_name = ?", "37signals") }`.
            #[scope]
            pub fn open(q: Query<$name>) -> Query<$name> {
                q.filter($name::firm_name.eq("37signals"))
            }
            /// `scope :available, -> { open }`.
            #[scope]
            pub fn available(q: Query<$name>) -> Query<$name> {
                q.open()
            }
        }
    )+};
}
accounts!(
    Account = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    SubAccount = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    PgAccount = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    PgSubAccount = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
);
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relations__test_relation_with_private_kernel_method() {
    /// The rows of a scope called on `accounts` (or `sub_accounts`), under the class Rails recorded.
    macro_rules! check_scopes {
        ($tx:expr, $model:ident, $class:literal, $open:literal, $available:literal) => {
            let accounts = $model::query();
            let rows = accounts.clone().open().all().on($tx).await.unwrap();
            check($open, &Relation($class, rows));
            let rows = accounts.available().all().on($tx).await.unwrap();
            check($available, &Relation($class, rows));
        };
    }
    let cx = Cx::new(&["accounts", "topics"]).await;
    let tx = cx.tx().await;
    if loco_orm_conformance::oracle::Dialect::current()
        == loco_orm_conformance::oracle::Dialect::Postgres
    {
        check_scopes!(&tx, PgAccount, "Account", "L2419", "L2420");
        check_scopes!(&tx, PgSubAccount, "SubAccount", "L2423", "L2424");
    } else {
        check_scopes!(&tx, Account, "Account", "L2419", "L2420");
        check_scopes!(&tx, SubAccount, "SubAccount", "L2423", "L2424");
    }
    let first = Topic::find(1).on(&tx).await.unwrap();
    let open = first.related(Topic::open_replies).all().on(&tx).await;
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
    let blank = || raw_expr::<i64>("");
    let plain = Topic::query().to_sql(dialect).unwrap();
    let grouped = Topic::query().group_records(blank());
    // Rails has a test for each method that takes a list, all with this one assertion: the list stays empty. A blank
    // name of an association (`includes`, `preload`, `eager_load`) does not compile.
    for (method, empty) in [
        (
            "annotate",
            Topic::query().annotate("").values().annotate.is_empty(),
        ),
        (
            "extending",
            Topic::query().extending::<()>().extensions().is_empty(),
        ),
        ("group", grouped.to_sql(dialect).unwrap() == plain),
        (
            "joins",
            Topic::query().joins_sql("").values().joins.is_empty(),
        ),
        (
            "optimizer_hints",
            Topic::query()
                .optimizer_hints("")
                .values()
                .optimizer_hints
                .is_empty(),
        ),
        (
            "order",
            Topic::query()
                .order(blank())
                .order_values(dialect)
                .unwrap()
                .is_empty(),
        ),
        (
            "references",
            Topic::query().references(()).references_values().is_empty(),
        ),
        (
            "select",
            Topic::query()
                .narrow_select(blank())
                .select_values()
                .is_empty(),
        ),
        (
            "unscope",
            Topic::query().unscope(()).values().unscope.is_empty(),
        ),
    ] {
        if !empty {
            eprintln!("{method} keeps the blank value");
        }
        check_held("L2513#0", &["assert_empty"], empty);
    }
}
