//! `adapters/postgresql/money_test.rb` (D2911): the `money` column type. Rails reads money as a `BigDecimal`.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::Money;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::{is_binary, Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use rust_decimal::prelude::FromPrimitive as _;
use serde_json::{json, Value};

#[model(table_name = "postgresql_moneys")]
pub struct PostgresqlMoney {
    pub id: Id<PostgresqlMoney>,
    pub wealth: Option<Money>,
    #[column(default)]
    pub depth: Option<Money>,
}

/// `setup`: `set lc_monetary = 'C'` and the table.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    raw::execute("set lc_monetary = 'C'")
        .run()
        .on(m.db())
        .await
        .unwrap();
    m.apply(|s| {
        s.create_table("postgresql_moneys", |t| {
            t.id();
            t.money("wealth").null();
            t.money("depth")
                .default("150.55".parse::<Decimal>().unwrap())
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// A `BigDecimal` as the oracle writes it.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn dec(m: &Option<Money>) -> Value {
    m.as_ref()
        .map_or(Value::Null, |m| json!({"__decimal": m.0.to_string()}))
}

#[tokio::test]
async fn adapters__postgresql__money__test_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = m
        .db()
        .schema()
        .column("postgresql_moneys", "wealth")
        .await
        .unwrap()
        .unwrap();
    check("L28", &Sym::new(&c.rails_type()));
    check("L29", &c.sql_type);
    check("L30", &c.scale);
    check("L31", &!c.array);
    check("L34", &!is_binary::<PostgresqlMoney>("wealth"));
}

#[tokio::test]
async fn adapters__postgresql__money__test_default() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // `column_defaults["depth"]`, then `new.depth`, then its text before the type cast.
    let c = m
        .db()
        .schema()
        .column("postgresql_moneys", "depth")
        .await
        .unwrap()
        .unwrap();
    let text = match c.default {
        Some(
            loco_orm::reflect::DbDefault::Literal(s) | loco_orm::reflect::DbDefault::Expression(s),
        ) => Some(s.split('\'').nth(1).unwrap_or(&s).to_owned()),
        None => None,
    };
    check("L38", &dec(&text.as_deref().map(Money::cast)));
    let new = PostgresqlMoney::new().new_record(m.db()).await.unwrap();
    check("L39", &dec(&new.get(PostgresqlMoney::depth)));
    // A new record keeps no text of its default: this is the catalog's.
    check("L40", &text);
}

#[tokio::test]
async fn adapters__postgresql__money__test_money_values() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '567.89'::money)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (2, '-567.89'::money)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let first = PostgresqlMoney::find(Id::new(1)).on(m.db()).await.unwrap();
    let second = PostgresqlMoney::find(Id::new(2)).on(m.db()).await.unwrap();
    check("L49", &dec(&first.wealth));
    check("L50", &dec(&second.wealth));
    // `query_value("SELECT wealth ..")`: the same value through the raw API.
    let v1 = raw::query::<(Money,)>("SELECT wealth FROM postgresql_moneys WHERE id = 1")
        .all()
        .on(m.db())
        .await
        .unwrap()
        .remove(0)
        .0;
    let v2 = raw::query::<(Money,)>("SELECT wealth FROM postgresql_moneys WHERE id = 2")
        .all()
        .on(m.db())
        .await
        .unwrap()
        .remove(0)
        .0;
    check("L51", &dec(&Some(v1)));
    check("L52", &dec(&Some(v2)));
}

#[tokio::test]
async fn adapters__postgresql__money__test_sum_with_type_cast() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '123.45'::money)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let sum = PostgresqlMoney::query()
        .select(sum(raw_expr::<Money>("id * wealth")))
        .one()
        .on(m.db())
        .await
        .unwrap();
    check("L86", &dec(&sum));
}

#[tokio::test]
async fn adapters__postgresql__money__test_pluck_with_type_cast() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '123.45'::money)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let rows: Vec<Option<Money>> = PostgresqlMoney::query()
        .select(raw::condition("id * wealth").expr::<Money>())
        .all()
        .on(m.db())
        .await
        .unwrap();
    check("L92", &rows.iter().map(dec).collect::<Vec<_>>());
}

#[tokio::test]
async fn adapters__postgresql__money__test_create_and_update_money() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // `create(wealth: +"987.65")`: the string cast to money
    let money = PostgresqlMoney::new()
        .set(PostgresqlMoney::wealth, Some(Money::cast("987.65")))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L103", &dec(&money.wealth));
    let new_value = Money("123.45".parse().unwrap());
    let saved = money
        .change()
        .set(PostgresqlMoney::wealth, Some(new_value))
        .update()
        .on(m.db())
        .await
        .unwrap();
    let back = PostgresqlMoney::find(saved.id).on(m.db()).await.unwrap();
    check("L109", &dec(&back.wealth));
}

#[tokio::test]
async fn adapters__postgresql__money__test_update_all_with_money_numeric() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let money = PostgresqlMoney::new().create().on(m.db()).await.unwrap();
    // `update_all(wealth: 123.45)`: a float cast to money
    PostgresqlMoney::filter(PostgresqlMoney::id.ne(Id::new(0)))
        .change()
        .set(
            PostgresqlMoney::wealth,
            loco_orm::Decimal::from_f64(123.45).map(Money),
        )
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    let back = PostgresqlMoney::find(money.id).on(m.db()).await.unwrap();
    check("L133", &dec(&back.wealth));
}

#[tokio::test]
async fn adapters__postgresql__money__test_update_all_with_money_string() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let money = PostgresqlMoney::new().create().on(m.db()).await.unwrap();
    // `update_all(wealth: "987.65")`: a string cast to money
    PostgresqlMoney::filter(PostgresqlMoney::id.ne(Id::new(0)))
        .change()
        .set(PostgresqlMoney::wealth, Some(Money::cast("987.65")))
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    let back = PostgresqlMoney::find(money.id).on(m.db()).await.unwrap();
    check("L117", &dec(&back.wealth));
}

#[tokio::test]
async fn adapters__postgresql__money__test_update_all_with_money_big_decimal() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let money = PostgresqlMoney::new().create().on(m.db()).await.unwrap();
    // `update_all(wealth: "123.45".to_d)`: a BigDecimal cast to money
    PostgresqlMoney::filter(PostgresqlMoney::id.ne(Id::new(0)))
        .change()
        .set(
            PostgresqlMoney::wealth,
            Some(Money("123.45".parse().unwrap())),
        )
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    let back = PostgresqlMoney::find(money.id).on(m.db()).await.unwrap();
    check("L125", &dec(&back.wealth));
}

/// `OID::Money#cast` of a string, as the oracle writes the `BigDecimal`.
fn cast(s: &str) -> Value {
    dec(&Some(Money::cast(s)))
}

#[tokio::test]
async fn adapters__postgresql__money__test_money_type_cast() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for s in ["12,345,678.12", "12.345.678,12", "0.12", "0,12"] {
        check("L64", &cast(s));
        check("L65", &cast(&format!("${s}")));
        check("L67", &cast(&format!("-{s}")));
        check("L68", &cast(&format!("-${s}")));
        check("L70", &cast(&format!("({s})")));
        check("L71", &cast(&format!("(${s})")));
    }
}

#[tokio::test]
async fn adapters__postgresql__money__test_money_regex_backtracking() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `Timeout.timeout(0.1)`: a long run of separators is cast in linear time (the cast is not a regular expression).
    let commas = format!("${}.11!", ",".repeat(100_000));
    let points = format!("${},11!", ".".repeat(100_000));
    let started = std::time::Instant::now();
    let zeros = (cast(&commas), cast(&points));
    let in_time = started.elapsed() < std::time::Duration::from_millis(100);
    check("L78", &in_time.then_some(zeros.0));
    check("L79", &in_time.then_some(zeros.1));
}
