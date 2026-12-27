//! What a database says about itself.
use loco_orm::migrate::DumpOptions;

use super::*;

#[tokio::test]
async fn postgres_lists_what_it_holds() {
    for db in shops("own_qc_catalog").await {
        if db.dialect() != Dialect::Postgres {
            continue;
        }
        let schema = db.schema().current_schema().await.unwrap();
        for sql in [
            "CREATE VIEW loud AS SELECT name FROM shops WHERE rank > 0",
            "CREATE MATERIALIZED VIEW kept AS SELECT name FROM shops",
            "CREATE TYPE mood AS ENUM ('sad', 'ok')",
            "CREATE EXTENSION IF NOT EXISTS postgres_fdw",
            "CREATE SERVER elsewhere FOREIGN DATA WRAPPER postgres_fdw",
            "CREATE FOREIGN TABLE afar (id bigint) SERVER elsewhere",
        ] {
            // The server and the extension belong to the database, not to the test's own schema.
            if sql.contains("elsewhere FOREIGN") {
                run(&db, "DROP SERVER IF EXISTS elsewhere CASCADE").await;
            }
            run(&db, sql).await;
        }
        let about = db.schema();
        let views = about.views().await.unwrap();
        assert!(
            views.iter().any(|v| v == "loud") && !views.iter().any(|v| v == "shops"),
            "{views:?}"
        );
        assert!(about.view_exists("loud").await.unwrap());

        let enums = about.enums().await.unwrap();
        assert_eq!(enums.len(), 1);
        assert_eq!(
            (enums[0].name.as_str(), enums[0].values.as_slice()),
            ("mood", &["sad".to_owned(), "ok".to_owned()][..])
        );

        assert_eq!(about.foreign_tables().await.unwrap(), ["afar"]);
        assert!(about.foreign_table_exists("afar").await.unwrap());
        assert!(!about.foreign_table_exists("shops").await.unwrap());

        let extensions = about.extensions().await.unwrap();
        assert!(
            extensions.iter().any(|e| e.ends_with("postgres_fdw")),
            "{extensions:?}"
        );
        assert!(about.schema_names().await.unwrap().contains(&schema));
        assert!(about
            .table_exists(&format!("{schema}.shops"))
            .await
            .unwrap());
        assert!(!about
            .table_exists(&format!("{schema}.nothing"))
            .await
            .unwrap());
        assert!(!about
            .table_exists("information_schema.shops")
            .await
            .unwrap());

        let name = raw::query::<(String,)>("SELECT current_database()::text");
        assert_eq!(
            about.current_database().await.unwrap(),
            name.one().on(&db).await.unwrap().0
        );
        assert_eq!(about.encoding().await.unwrap(), "UTF8");
        assert_eq!(about.table_alias_length().await.unwrap(), 63);
        run(&db, "DROP SERVER elsewhere CASCADE").await;
    }
}

/// A view is part of the dumped schema with the query that defines it.
#[tokio::test]
async fn a_dumped_schema_has_its_views() {
    for db in shops("own_qc_dump").await {
        run(
            &db,
            "CREATE VIEW loud AS SELECT name FROM shops WHERE rank > 0",
        )
        .await;
        let dump = db.dump_schema(&DumpOptions::default()).await.unwrap();
        let text = format!("{dump:?}");
        assert!(text.contains("loud") && text.contains("rank > 0"), "{text}");
    }
}
