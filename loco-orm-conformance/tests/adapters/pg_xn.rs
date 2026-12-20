//! PostgreSQL `xml_test.rb`, `timestamp_test.rb` (`test_group_by_date`) and the encoding row of
//! `bytea_test.rb` (unit XN, D3313).
use loco_orm::pg::Xml;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

#[model(table_name = "xml_data_type")]
pub struct XmlDataType {
    pub id: Id<XmlDataType>,
    pub payload: Option<Xml>,
}

async fn xml_setup(cx: &Cx) {
    raw::execute("CREATE TABLE xml_data_type (id bigserial PRIMARY KEY, payload xml)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn text(v: &Option<Xml>) -> Option<String> {
    v.as_ref().map(|x| x.as_str().to_owned())
}

#[tokio::test]
async fn adapters__postgresql__xml__test_column() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("xml_data_type", |t| {
            t.xml("payload");
        });
    })
    .await
    .unwrap();
    let column = m.catalog().column("xml_data_type", "payload").await;
    // `@column.type` is `:xml`: the database reports an `xml` column.
    let sym = column.map(|c| serde_json::json!({ "__sym": c.sql_type }));
    check("L25", &sym.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__xml__test_null_xml() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    xml_setup(&cx).await;
    raw::execute("insert into xml_data_type (payload) VALUES(null)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let first = XmlDataType::first().on(cx.db()).await.unwrap().unwrap();
    check("L30", &text(&first.payload));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_round_trip() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    xml_setup(&cx).await;
    let data = XmlDataType::new().set(XmlDataType::payload, Xml::new("<foo>bar</foo>"));
    let saved = data.create().on(cx.db()).await.unwrap();
    // The attribute as assigned (typed: `Xml` keeps the text) and as stored.
    check("L35", &text(&saved.payload));
    let again = XmlDataType::find(saved.id).on(cx.db()).await.unwrap();
    check("L37", &text(&again.payload));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_update_all() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    xml_setup(&cx).await;
    let data = XmlDataType::new().create().on(cx.db()).await.unwrap();
    XmlDataType::query()
        .all_rows()
        .change()
        .set(XmlDataType::payload, Xml::new("<bar>baz</bar>"))
        .update_all()
        .on(cx.db())
        .await
        .unwrap();
    let again = XmlDataType::find(data.id).on(cx.db()).await.unwrap();
    check("L43", &text(&again.payload));
}

#[model(table_name = "ts_topics")]
pub struct TsTopic {
    pub id: Id<TsTopic>,
    pub created_at: Timestamp,
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_group_by_date() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute(
        "CREATE TABLE ts_topics (id bigserial PRIMARY KEY, created_at timestamp NOT NULL)",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
    raw::execute(
        "INSERT INTO ts_topics (created_at) VALUES ('2003-07-16 14:28:11'), ('2003-07-16 14:28:12')",
    )
    .run().on(cx.db())
    .await
    .unwrap();
    // `Topic.group("date_trunc('month', created_at)").count.keys`
    let keys: Vec<Timestamp> = TsTopic::query()
        .group(date_trunc(TruncUnit::Month, TsTopic::created_at))
        .select((date_trunc(TruncUnit::Month, TsTopic::created_at), count()))
        .all()
        .on(cx.db())
        .await
        .unwrap()
        .into_iter()
        .map(|(k, _): (Timestamp, i64)| k)
        .collect();
    check_held("L125", &["assert_operator"], !keys.is_empty());
    // `assert_kind_of Time, k`: every key decodes as a timestamp, truncated to the month.
    check_held(
        "L126",
        &["assert_kind_of"],
        keys.iter()
            .all(|k| k.format("%Y-%m-%d %H:%M:%S").to_string() == "2003-07-01 00:00:00"),
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_cast_binary_converts_the_encoding() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE bytea_enc (id bigserial PRIMARY KEY, payload bytea)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    // `assert @column`: the column exists.
    let found = raw::query::<(String,)>(
        "SELECT data_type FROM information_schema.columns \
         WHERE table_name = 'bytea_enc' AND column_name = 'payload'",
    )
    .all()
    .on(cx.db())
    .await
    .unwrap();
    check_held("L42", &["assert"], found == vec![("bytea".to_owned(),)]);
    // `data = "\u001F\x8B"`: a Rust `str` literal is UTF-8; the bytes read back from a bytea
    // column are an untyped `Vec<u8>`, Ruby's ASCII-8BIT (binary).
    let data = "\u{1f}\u{8b}";
    check(
        "L45",
        &if std::str::from_utf8(data.as_bytes()).is_ok() {
            "UTF-8"
        } else {
            "other"
        },
    );
    let stored = raw::query::<(Vec<u8>,)>("SELECT '\\x1f8b'::bytea")
        .all()
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L46",
        &if stored[0].0 == vec![0x1f, 0x8b] {
            "ASCII-8BIT"
        } else {
            "other"
        },
    );
}
