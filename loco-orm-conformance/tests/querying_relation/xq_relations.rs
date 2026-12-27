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

/// `SubAccount` (`account.rb`).
#[model(table_name = "accounts")]
pub struct SubAccount {
    pub id: Id<SubAccount>,
    pub firm_name: Option<String>,
}

#[scopes]
impl SubAccount {
    #[scope]
    pub fn open(q: Query<SubAccount>) -> Query<SubAccount> {
        q.filter(SubAccount::firm_name.eq("37signals"))
    }
    #[scope]
    pub fn available(q: Query<SubAccount>) -> Query<SubAccount> {
        q.open()
    }
}

fn raw_ids<M>(ids: &[Id<M>]) -> Vec<i64> {
    ids.iter().map(|id| *id.get()).collect()
}

#[tokio::test]
async fn relations__test_relation_with_private_kernel_method() {
    use loco_orm_conformance::ar::assoc::a5::{self, AccountScopes as _};
    let cx = Cx::new(&["accounts", "topics"]).await;
    let tx = cx.tx().await;
    // `scope :open` and `scope :available, -> { open }` are scopes of the model. The table's 64-character column is read
    // by a model of each dialect, so the rows compared are read by the keys the scopes answer.
    let open = a5::Account::open().ids().on(&tx).await.unwrap();
    let available = a5::Account::query().available().ids().on(&tx).await;
    // `class SubAccount < Account`: a model of its own over the same table, with its parent's scopes.
    let sub_open = SubAccount::query().open().ids().on(&tx).await.unwrap();
    let sub_available = SubAccount::query().available().ids().on(&tx).await;
    let by_scope = [
        ("L2419", "Account", raw_ids(&open)),
        ("L2420", "Account", raw_ids(&available.unwrap())),
        ("L2423", "SubAccount", raw_ids(&sub_open)),
        ("L2424", "SubAccount", raw_ids(&sub_available.unwrap())),
    ];
    for (key, class, ids) in by_scope {
        if loco_orm_conformance::oracle::Dialect::current()
            == loco_orm_conformance::oracle::Dialect::Postgres
        {
            let keys = ids.into_iter().map(Id::new);
            let rows = PgAccount::filter(PgAccount::id.in_list(keys)).all();
            check(key, &Relation(class, rows.on(&tx).await.unwrap()));
        } else {
            let keys = ids.into_iter().map(Id::new);
            let rows = Account::filter(Account::id.in_list(keys)).all();
            check(key, &Relation(class, rows.on(&tx).await.unwrap()));
        }
    }
    // `has_many :open_replies, -> { open }`, with `def self.open = approved` on `Reply`.
    let first = Topic::find(1).on(&tx).await.unwrap();
    let open = first.related(Topic::open_replies).all().on(&tx).await;
    check("L2426", &Relation("Reply", open.unwrap()));
}

/// `test "#{method} with blank value"`, once per method that takes a list: a blank string adds nothing to the query.
/// Relations and columns are typed, so `includes`, `eager_load`, `preload`, `left_outer_joins`, `references` and
/// `unscope` take no string: theirs is the empty list, `()`. The other methods take a raw text.
#[tokio::test]
async fn relations__test_method_with_blank_value() {
    use loco_orm::sql::raw_expr;
    let cx = Cx::new(&["accounts"]).await;
    let dialect = cx.db().dialect();
    let plain = Topic::query().to_sql(dialect).unwrap();
    let blank = || raw_expr::<i64>("");
    let same = |q: &Query<Topic>| q.to_sql(dialect).unwrap() == plain;
    let topics = Topic::query;
    // Each method on the test of its name: its values are empty, and the statement is the plain one.
    let of = |method: &str, values: usize, statement: bool| {
        loco_orm_conformance::oracle::use_test(&format!("test_{method}_with_blank_value"));
        check_held("L2513", &["assert_empty"], values == 0 && statement);
    };
    let q = topics().annotate("");
    of("annotate", q.values().annotate.len(), same(&q));
    let q = topics().group_records(blank());
    of("group", 0, same(&q));
    let q = topics().joins_sql("");
    of("joins", q.values().joins.len(), same(&q));
    let q = topics().optimizer_hints("");
    let hints = q.values().optimizer_hints.len();
    of("optimizer_hints", hints, same(&q));
    let q = topics().order(blank());
    of("order", q.order_values(dialect).unwrap().len(), same(&q));
    let q = topics().narrow_select(blank());
    of("select", q.select_values().len(), same(&q));
    let q = topics().references(());
    of("references", q.references_values().len(), same(&q));
    let q = topics().unscope(());
    of("unscope", q.values().unscope.len(), same(&q));
    let q = topics().left_outer_joins(());
    let joined = q.values().left_outer_joins.len();
    of("left_outer_joins", joined, same(&q));
    let q = topics().includes(());
    of("includes", usize::from(q.eager_loading()), same(&q));
    let q = topics().preload(());
    of("preload", usize::from(q.eager_loading()), same(&q));
    let q = topics().eager_load(());
    of("eager_load", usize::from(q.eager_loading()), same(&q));
}
