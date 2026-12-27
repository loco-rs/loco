//! `adapters/postgresql/bit_string_test.rb` and `quoting_test.rb#test_quote_bit_string` (D3205).
//! `BitString` is a typed value: text that is not bits (or `0x` hex) does not parse, so it never
//! reaches the database and there is nothing to quote.
use loco_orm::migrate::reflect::{DbColumn, PgKind};
use loco_orm::pg::BitString;
use loco_orm::raw;
use loco_orm::NewRow;
use loco_orm_conformance::mig::{is_binary, Sym};
use loco_orm_conformance::oracle::{check_held, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

#[model(table_name = "postgresql_bit_strings")]
pub struct PostgresqlBitString {
    pub id: Id<PostgresqlBitString>,
    pub a_bit: Option<BitString>,
    pub a_bit_varying: Option<BitString>,
    pub another_bit: Option<BitString>,
    pub another_bit_varying: Option<BitString>,
}

fn bits(s: &str) -> BitString {
    s.parse().unwrap()
}

/// `PostgresqlBitStringTest#setup`.
async fn setup(cx: &Cx) {
    raw::execute(
        "CREATE TABLE postgresql_bit_strings (id bigserial PRIMARY KEY, \
         a_bit bit(8) DEFAULT B'00000011', a_bit_varying bit varying(4) DEFAULT B'0011', \
         another_bit bit(1), another_bit_varying bit varying)",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

async fn column(cx: &Cx, name: &str) -> DbColumn {
    let cols = cx
        .db()
        .schema()
        .columns("postgresql_bit_strings")
        .await
        .unwrap();
    cols.into_iter().find(|c| c.name == name).unwrap()
}

/// `column.type`: the Rails symbol of the type the database reports.
fn column_type(c: &DbColumn) -> Sym {
    Sym::new(match c.pg_kind() {
        Some(PgKind::Bit) => "bit",
        Some(PgKind::VarBit) => "bit_varying",
        _ => "other",
    })
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_bit_string_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let c = column(&cx, "a_bit").await;
    check("L30", &column_type(&c));
    check("L31", &c.sql_type);
    check("L32", &!c.array);
    check("L35", &!is_binary::<PostgresqlBitString>("a_bit"));
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_bit_string_varying_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let c = column(&cx, "a_bit_varying").await;
    check("L40", &column_type(&c));
    check("L41", &c.sql_type);
    check("L42", &!c.array);
    check("L45", &!is_binary::<PostgresqlBitString>("a_bit_varying"));
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_default() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `column_defaults[..]` is the default as the database stores it.
    let a = column(&cx, "a_bit").await;
    check("L49", &a.default_text().map(str::to_owned));
    // `PostgresqlBitString.new`: the unsaved record holds the defaults.
    let made = PostgresqlBitString::new().unsaved(cx.db()).await.unwrap();
    check(
        "L50",
        &made.get(PostgresqlBitString::a_bit).map(|b| b.to_string()),
    );
    let v = column(&cx, "a_bit_varying").await;
    check("L52", &v.default_text().map(str::to_owned));
    check(
        "L53",
        &made
            .get(PostgresqlBitString::a_bit_varying)
            .map(|b| b.to_string()),
    );
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_assigning_invalid_hex_string_raises_exception() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // Text that is not bits is no `BitString`, so a record cannot be given it; sent as text past the model, the
    // server refuses it.
    let assigned = |text: &str| text.parse::<BitString>().is_ok();
    check_held("L64#0", &["assert_raises"], !assigned("FF"));
    check_held("L65#0", &["assert_raises"], !assigned("F"));
    let hex_bit = raw::execute("INSERT INTO postgresql_bit_strings (a_bit) VALUES ('FF')")
        .run()
        .on(cx.db())
        .await;
    check_err("L64#0", &hex_bit);
    let hex_varying =
        raw::execute("INSERT INTO postgresql_bit_strings (a_bit_varying) VALUES ('F')")
            .run()
            .on(cx.db())
            .await;
    check_err("L65#0", &hex_varying);
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_roundtrip() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let r = PostgresqlBitString::new()
        .set(PostgresqlBitString::a_bit, bits("00001010"))
        .set(PostgresqlBitString::a_bit_varying, bits("0101"))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L71", &r.a_bit.as_ref().map(ToString::to_string));
    check("L72", &r.a_bit_varying.as_ref().map(ToString::to_string));
    check("L73", &r.another_bit.as_ref().map(ToString::to_string));
    check(
        "L74",
        &r.another_bit_varying.as_ref().map(ToString::to_string),
    );
    let r = r
        .change()
        .set(PostgresqlBitString::a_bit, bits("11111111"))
        .set(PostgresqlBitString::a_bit_varying, bits("0xF"))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let r = r.reload().on(cx.db()).await;
    check_held("L80", &["assert"], r.is_ok());
    let r = r.unwrap();
    check("L81", &r.a_bit.as_ref().map(ToString::to_string));
    check("L82", &r.a_bit_varying.as_ref().map(ToString::to_string));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_bit_string() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails serialises the text to nil and quotes that. Here it is no `BitString`, so there is no value to quote.
    let value = "'); SELECT * FROM users; /*\n01\n*/--";
    check("L53", &BitString::parse(value).map(|b| b.to_string()));
}
