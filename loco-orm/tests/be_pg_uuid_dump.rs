//! Schema dump of uuid columns and primary keys (Rails `uuid_test.rb` schema dumper cases).
use loco_orm::migrate::DumpOptions;
use loco_orm::{raw, Db};

#[tokio::test]
async fn uuid_keys_and_columns_dump_with_their_defaults() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS bud_plain",
        "DROP TABLE IF EXISTS bud_nodefault",
        "CREATE TABLE bud_plain (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar, other_uuid uuid DEFAULT gen_random_uuid(), guid uuid)",
        "CREATE TABLE bud_nodefault (id uuid PRIMARY KEY, name varchar)",
    ] {
        raw::execute(sql).run(&db).await.unwrap();
    }
    let out = db
        .dump_schema(&DumpOptions::new().only(&["bud_plain", "bud_nodefault"]))
        .await
        .unwrap()
        .render();
    let plain = out
        .split("create_table")
        .find(|t| t.contains("bud_plain"))
        .unwrap();
    assert!(plain.contains("t.uuid(\"guid\")"), "{plain}");
    assert!(plain.contains("gen_random_uuid()"), "{plain}");
    let none = out
        .split("create_table")
        .find(|t| t.contains("bud_nodefault"))
        .unwrap();
    assert!(
        none.contains("uuid") && !none.contains("gen_random_uuid"),
        "{none}"
    );
    println!("{plain}\n{none}");
}
