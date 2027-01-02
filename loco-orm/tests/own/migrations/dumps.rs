//! What a dump writes for the parts of an index or a constraint the DSL has no word for.
use loco_orm::migrate::{DumpOptions, DumpSchemas, Schema};
use loco_orm::{raw, Db, Reflect};

use super::common::{pg, pg_database, sqlite};
use super::up;

async fn dump(db: &Db) -> String {
    db.dump_schema(&DumpOptions::new()).await.unwrap().render()
}

#[tokio::test]
async fn the_collation_of_an_index_is_dumped() {
    let sqlite = sqlite().await;
    up(&sqlite, 1, |s| {
        s.create_table("notes", |t| {
            t.string("title");
            t.string("kind");
        });
        s.execute(
            "CREATE INDEX by_title ON notes (title COLLATE NOCASE DESC, kind) WHERE kind <> 'x'",
        );
        s.execute("CREATE INDEX by_kind ON notes (kind) WHERE title <> 'collate'");
    })
    .await
    .unwrap();
    let text = dump(&sqlite).await;
    assert!(
        text.contains(
            r#"t.index(Vec::<&str>::new()).expression("title COLLATE NOCASE DESC, kind").name("by_title").where_("kind <> 'x'");"#
        ),
        "{text}"
    );
    assert!(
        text.contains(r#"t.index("kind").name("by_kind")"#),
        "{text}"
    );

    let Some(db) = pg("mg_dump_collation").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("notes", |t| {
            t.string("title");
            t.string("kind");
        });
        s.execute(r#"CREATE INDEX by_title ON notes (title COLLATE "C" DESC, kind)"#);
        s.execute("CREATE INDEX by_lower ON notes (lower(title) text_pattern_ops DESC NULLS LAST)");
        s.execute("CREATE INDEX by_kind ON notes (kind DESC)");
        s.execute(
            "CREATE INDEX by_case ON notes ((CASE WHEN kind = 'a  ( b' THEN 1 ELSE 2 END) DESC)",
        );
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    for call in [
        r#"t.index(Vec::<&str>::new()).expression("title COLLATE \"C\" DESC, kind").name("by_title");"#,
        r#"t.index(Vec::<&str>::new()).expression("lower(title::text) text_pattern_ops DESC NULLS LAST").name("by_lower");"#,
        r#"t.index("kind").name("by_kind").desc("kind");"#,
        "WHEN kind::text = 'a  ( b'::text THEN 1 ELSE 2 END",
    ] {
        assert!(text.contains(call), "{call}\n{text}");
    }
}

#[tokio::test]
async fn a_constraint_the_dsl_cannot_say_is_dumped_as_its_statement() {
    let Some(db) = pg("mg_dump_constraints").await else {
        return;
    };
    let statements = [
        "ALTER TABLE parts ADD CONSTRAINT positive CHECK ((n > 0)) NO INHERIT",
        "ALTER TABLE parts ADD CONSTRAINT whole FOREIGN KEY (a, b) REFERENCES pairs(a, b) MATCH FULL",
        "ALTER TABLE parts ADD CONSTRAINT partly FOREIGN KEY (a, c) REFERENCES pairs(a, b) ON DELETE SET NULL (c)",
    ];
    up(&db, 1, |s| {
        s.create_table("pairs", |t| {
            t.integer("a");
            t.integer("b");
            t.index(["a", "b"]).unique();
        });
        s.create_table("parts", |t| {
            t.integer("a");
            t.integer("b");
            t.integer("c");
            t.integer("n");
            t.check_constraint("small", "n < 10");
        });
        s.execute("ALTER TABLE parts ADD CONSTRAINT positive CHECK (n > 0) NO INHERIT");
        s.execute("ALTER TABLE parts ADD CONSTRAINT whole FOREIGN KEY (a, b) REFERENCES pairs (a, b) MATCH FULL");
        s.execute(
            "ALTER TABLE parts ADD CONSTRAINT partly FOREIGN KEY (a, c) REFERENCES pairs (a, b) ON DELETE SET NULL (c)",
        );
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    for sql in statements {
        assert!(
            text.contains(&format!("s.execute(\"{sql}\");")),
            "{sql}\n{text}"
        );
    }
    assert!(
        text.contains(r#"t.check_constraint("small", "n < 10");"#),
        "{text}"
    );
    assert!(!text.contains("add_foreign_key"), "{text}");
    let checks = db.schema().check_constraints("parts").await.unwrap();
    assert!(checks.iter().any(|c| c.expression == "n > 0"), "{checks:?}");
}

#[tokio::test]
async fn a_column_of_any_postgres_type_keeps_its_place() {
    fn types(s: &mut loco_orm::migrate::Schema) {
        s.execute("CREATE TYPE mood AS ENUM ('sad', 'ok')");
        s.execute("CREATE TYPE spot AS (x integer, y integer)");
        s.execute("CREATE DOMAIN positive AS integer CHECK (VALUE > 0)");
    }
    let Some(made) = pg("mg_dump_order_made").await else {
        return;
    };
    up(&made, 1, |s| {
        types(s);
        s.execute(
            "CREATE TABLE odd (id bigserial PRIMARY KEY, a tsquery NOT NULL, b interval(3), \
             c interval day to second(2), d timetz(3) NOT NULL, e macaddr8, f pg_lsn, g inet[], \
             h bit varying(4)[], i mood[] NOT NULL DEFAULT '{sad}', j spot, k positive DEFAULT 3, \
             l \"char\", m name, n jsonpath, last varchar NOT NULL)",
        );
    })
    .await
    .unwrap();
    let Some(written) = pg("mg_dump_order_written").await else {
        return;
    };
    up(&written, 1, |s| {
        types(s);
        s.create_table("odd", |t| {
            t.id();
            t.tsquery("a");
            t.composite("b", "interval(3)").null();
            t.composite("c", "interval day to second(2)").null();
            t.composite("d", "time(3) with time zone");
            t.composite("e", "macaddr8").null();
            t.composite("f", "pg_lsn").null();
            t.composite("g", "inet[]").null();
            t.composite("h", "bit varying(4)[]").null();
            t.composite("i", "mood[]").default_sql("'{sad}'");
            t.composite("j", "spot").null();
            t.composite("k", "positive").null().default(3);
            t.composite("l", "\"char\"").null();
            t.composite("m", "name").null();
            t.composite("n", "jsonpath").null();
            t.string("last");
        });
    })
    .await
    .unwrap();
    let text = dump(&made).await;
    assert!(!text.contains("ADD COLUMN"), "{text}");
    assert_eq!(text, dump(&written).await);
    let columns = |db: Db| async move {
        let columns = db.schema().columns("odd").await.unwrap();
        columns
            .iter()
            .map(|c| (c.name.clone(), c.sql_type.clone(), c.null))
            .collect::<Vec<_>>()
    };
    assert_eq!(columns(made).await, columns(written).await);
}

/// Three virtual tables, each with tables of its own in the file, and an ordinary table whose name
/// looks like one of those.
fn with_virtual_tables(s: &mut loco_orm::migrate::Schema) {
    s.create_virtual_table("places", "rtree", ["id", "min_x", "max_x"]);
    s.create_virtual_table("old_notes", "fts4", ["title"]);
    s.create_virtual_table("notes", "fts5", ["title"]);
    s.create_table("places_data", |t| {
        t.string("kind");
        t.index("kind");
    });
}

#[tokio::test]
async fn the_tables_a_virtual_table_keeps_are_not_dumped() {
    let db = sqlite().await;
    up(&db, 1, with_virtual_tables).await.unwrap();
    let schema = db.schema();
    let names: Vec<String> = schema
        .all_tables()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .filter(|name| !name.starts_with("schema_") && !name.starts_with("loco_"))
        .collect();
    assert_eq!(names, ["places_data"]);
    let text = dump(&db).await;
    for call in [
        r#"s.create_table("places_data""#,
        r#"s.create_virtual_table("places", "rtree""#,
        r#"s.create_virtual_table("old_notes", "fts4""#,
        r#"s.create_virtual_table("notes", "fts5""#,
    ] {
        assert!(text.contains(call), "{call}\n{text}");
    }
    assert_eq!(text.matches("create_").count(), 4, "{text}");
}

#[tokio::test]
async fn a_structure_file_with_virtual_tables_loads() {
    use loco_orm::structure::{dump, load, StructureDump};
    let dir = std::env::temp_dir().join(format!("loco_orm_virtual_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = |name: &str| format!("sqlite://{}/{name}.db?mode=rwc", dir.display());
    let from = Db::connect(&url("from")).await.unwrap();
    up(&from, 1, with_virtual_tables).await.unwrap();
    let file = dir.join("structure.sql");
    dump(&url("from"), &file, &StructureDump::default())
        .await
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("places_node"), "{text}");
    assert!(text.contains("places_data"), "{text}");
    load(&url("to"), &file).await.unwrap();
    let to = Db::connect(&url("to")).await.unwrap();
    assert_eq!(
        to.schema().tables().await.unwrap(),
        from.schema().tables().await.unwrap()
    );
    from.close().await;
    to.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_schema_with_virtual_tables_replaces_one_that_has_them() {
    let db = sqlite().await;
    up(&db, 1, with_virtual_tables).await.unwrap();
    let before = db.schema().tables().await.unwrap();
    let migrations =
        loco_orm::migrate::Migrations::new().add(1, "change", super::F(with_virtual_tables));
    loco_orm::migrate::Migrator::new(&db, migrations)
        .load_schema(with_virtual_tables)
        .await
        .unwrap();
    assert_eq!(db.schema().tables().await.unwrap(), before);
}

#[tokio::test]
async fn sqlite_keeps_a_table_the_dsl_would_make_another_way() {
    for statement in [
        "CREATE TABLE odd (id INTEGER PRIMARY KEY, a text, b text, UNIQUE (a, b))",
        "CREATE TABLE odd (id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL UNIQUE, a text)",
        "CREATE TABLE odd (id INTEGER PRIMARY KEY DESC, a text)",
        "CREATE TABLE odd (a text, b text, PRIMARY KEY (a, b DESC))",
        "CREATE TABLE odd (id INT PRIMARY KEY, a text)",
        "CREATE TABLE odd (id INTEGER PRIMARY KEY, a nvarchar(20))",
        "CREATE TABLE odd (id INTEGER PRIMARY KEY, a CLOB)",
        "CREATE TABLE odd (id INTEGER PRIMARY KEY, a numeric(8,2))",
    ] {
        let db = sqlite().await;
        super::run(&db, statement).await;
        let text = dump(&db).await;
        assert!(
            text.contains(&format!("s.execute(\"{statement}\");")),
            "{text}"
        );
    }
    let db = sqlite().await;
    super::run(
        &db,
        "CREATE TABLE plain (id INTEGER PRIMARY KEY, a varchar(20) UNIQUE, \
         \"desc\" text CHECK (\"desc\" <> 'desc'), n decimal(8,2))",
    )
    .await;
    let text = dump(&db).await;
    assert!(text.contains(r#"s.create_table("plain""#), "{text}");
}

/// The names, comments and defaults that loading a dump would otherwise change.
#[tokio::test]
async fn postgres_keeps_what_hangs_on_a_primary_key() {
    let Some(db) = pg("mg_dump_primary_key").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("rates", |t| {
            t.id();
            t.array("steps", |e| _ = e.decimal(6, 2));
            t.integer("n");
            t.index("n").name("by_n");
        });
        s.execute("ALTER TABLE rates ALTER steps SET DEFAULT '{}'::numeric(6,2)[]");
        s.execute("ALTER TABLE rates RENAME CONSTRAINT rates_pkey TO rate_key");
        s.execute("COMMENT ON CONSTRAINT rate_key ON rates IS 'the key'");
        s.execute("ALTER TABLE rates CLUSTER ON by_n");
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    let mut from = 0;
    for call in [
        "default_sql(\"'{}'::numeric(6,2)[]\")",
        "ALTER TABLE rates RENAME CONSTRAINT rates_pkey TO rate_key",
        "ALTER TABLE rates CLUSTER ON by_n",
        "COMMENT ON CONSTRAINT rate_key on rates",
    ] {
        let at = text[from..].find(call);
        from += at.unwrap_or_else(|| panic!("{call}\n{text}"));
    }
}

/// Each schema is read on its own: what one has from the other is not missing from the dump.
#[tokio::test]
async fn a_dump_of_two_schemas_holds_what_they_have_from_each_other() {
    let Some((db, _)) = pg_database("mg_two_schemas").await else {
        return;
    };
    up(&db, 1, |s| {
        for sql in [
            "CREATE SCHEMA app",
            "CREATE TYPE app.\"mood.now\" AS ENUM ('ok')",
            "CREATE COLLATION app.nocase (provider = icu, locale = 'und-u-ks-level2', deterministic = false)",
            "CREATE TABLE app.parents (id serial PRIMARY KEY, name text COLLATE app.nocase)",
            "CREATE TABLE app.empty ()",
            "CREATE TABLE kids (mood app.\"mood.now\", name text COLLATE app.nocase) INHERITS (app.parents)",
            "ALTER TABLE ONLY app.parents ALTER COLUMN name SET STATISTICS 40",
            "CREATE VIEW \"all.kids\" AS SELECT mood FROM kids",
            "CREATE VIEW app.moods AS SELECT mood FROM \"all.kids\"",
        ] {
            s.execute(sql);
        }
    })
    .await
    .unwrap();
    let options = DumpOptions::new().schemas(DumpSchemas::All);
    let dump = db.dump_schema(&options).await.unwrap();
    let text = dump.render();
    for part in [
        r#"s.create_table("app.parents""#,
        r#"t.serial("id").primary_key();"#,
        r#"t.text("name").collation(Collation::Named("app.\"nocase\"".into())).null();"#,
        r#"s.create_table("app.empty""#,
        r#"s.create_table("public.kids""#,
        r#"INHERITS (app.parents)"#,
        r#"CREATE VIEW "public"."all.kids""#,
        r#"CREATE VIEW "app"."moods""#,
        r#"ALTER TABLE ONLY \"app\".parents ALTER COLUMN name SET STATISTICS 40"#,
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains(".pg_"), "{text}");
    assert!(dump.not_dumped.is_empty(), "{:?}", dump.not_dumped);
}

/// `'a' || 'b'` starts and ends with a quote and is no single text.
#[tokio::test]
async fn a_default_of_several_texts_is_dumped_as_sql() {
    let made = sqlite().await;
    up(&made, 1, |s| {
        s.create_table("codes", |t| {
            t.string("joined").default_sql("'A' || '-' || 'B'");
            t.text("quoted").default_sql("'it''s' || ''''");
            t.date("day").default_sql("'2026-01-' || '02'");
            t.string("one").default("it's");
            t.string("empty").default("");
            t.string("quote").default("'");
        });
    })
    .await
    .unwrap();
    let text = dump(&made).await;
    for call in [
        r#"t.string("joined").default_sql("'A' || '-' || 'B'")"#,
        r#"t.text("quoted").default_sql("'it''s' || ''''")"#,
        r#"t.date("day").default_sql("'2026-01-' || '02'")"#,
        r#"t.string("one").default("it's")"#,
        r#"t.string("empty").default("")"#,
        r#"t.string("quote").default("'")"#,
    ] {
        assert!(text.contains(call), "no {call} in {text}");
    }
}

/// SQLite takes NULL in a key that is not the rowid, unless the table says `NOT NULL`.
#[tokio::test]
async fn a_key_that_takes_null_is_dumped_as_one() {
    let made = sqlite().await;
    up(&made, 1, |s| {
        s.execute("CREATE TABLE tags (code text primary key, label text)");
        s.execute("CREATE TABLE pairs (a bigint, b varchar(10) not null, primary key (a, b))");
        s.execute("CREATE TABLE rows (id integer primary key, n text)");
        s.execute("CREATE TABLE named (key integer primary key, n text)");
        s.execute("CREATE TABLE strict_key (code text not null primary key, label text)");
        s.execute("CREATE TABLE flat (code text primary key, label text) WITHOUT ROWID");
        s.create_table("loaded", |t| {
            t.text("code").primary_key().null();
            t.text("label").null();
        });
    })
    .await
    .unwrap();
    let text = dump(&made).await;
    assert!(text.contains("label text) WITHOUT ROWID"), "{text}");
    for call in [
        r#"t.text("code").primary_key().null();"#,
        r#"t.bigint("a").null();"#,
        r#"t.string("b").limit(10);"#,
        r#"t.integer("key").primary_key();"#,
        r#"t.text("code").primary_key();"#,
    ] {
        assert!(text.contains(call), "no {call} in {text}");
    }
    assert_eq!(
        text.matches(r#"t.text("code").primary_key().null();"#)
            .count(),
        2
    );
    assert_eq!(text.matches(r#"t.text("code").primary_key();"#).count(), 1);
    for table in ["tags", "loaded"] {
        let insert = format!("INSERT INTO {table} (code) VALUES (NULL)");
        raw::execute(&insert).run().on(&made).await.unwrap();
    }
}

/// What the dump of the next test says.
fn with_a_table_as_its_statement(s: &mut Schema) {
    s.create_table("pages", |t| {
        t.id();
        t.bigint("visit_id").null();
    });
    s.create_table("sessions", |t| {
        t.id();
        t.bigint("user_id").null();
    });
    s.create_table("users", |t| {
        t.id();
    });
    s.add_foreign_key("pages", "visits").column("visit_id");
    s.add_foreign_key("sessions", "users").column("user_id");
    s.execute(
        "CREATE TABLE visits (id integer PRIMARY KEY, session_id integer REFERENCES sessions (id)) STRICT",
    );
    s.execute("CREATE INDEX by_session ON visits (session_id)");
}

/// SQLite builds a table again to add a key, so a statement that names it comes after that.
#[tokio::test]
async fn a_table_kept_as_its_statement_comes_after_the_keys() {
    let made = sqlite().await;
    up(&made, 1, with_a_table_as_its_statement).await.unwrap();
    let text = dump(&made).await;
    let at = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("no {part} in {text}"))
    };
    let statement = at("s.execute(\"CREATE TABLE visits");
    assert!(
        at(r#"s.add_foreign_key("sessions", "users")"#) < statement,
        "{text}"
    );
    assert!(
        at(r#"s.add_foreign_key("pages", "visits")"#) < statement,
        "{text}"
    );
    assert!(statement < at("CREATE INDEX by_session"), "{text}");
    for (sql, held) in [
        ("INSERT INTO sessions (id, user_id) VALUES (1, 9)", false),
        ("INSERT INTO visits (id, session_id) VALUES (1, 9)", false),
        ("INSERT INTO pages (id, visit_id) VALUES (1, 9)", false),
        ("INSERT INTO visits (id, session_id) VALUES (1, NULL)", true),
        ("INSERT INTO pages (id, visit_id) VALUES (1, 1)", true),
    ] {
        let done = raw::execute(sql).run().on(&made).await;
        assert_eq!(done.is_ok(), held, "{sql}");
    }
}

/// What a default says by its cast, and where a sequence with a lowest value starts.
#[tokio::test]
async fn a_cast_default_and_a_sequence_with_bounds_are_dumped_whole() {
    let Some((db, _)) = pg_database("mg_dump_casts").await else {
        return;
    };
    up(&db, 1, |s| {
        s.execute("CREATE TABLE casts (cut text DEFAULT 'abcdef'::varchar(3), own varchar(4) DEFAULT 'abcdef', \
                   rounded numeric DEFAULT 2.7::integer, at timestamp DEFAULT '2026-01-02 03:04:05.6'::timestamp(0))");
        s.execute("CREATE TABLE low (id bigint GENERATED BY DEFAULT AS IDENTITY (MINVALUE 7), n int)");
        s.execute("CREATE TABLE below (id bigint GENERATED BY DEFAULT AS IDENTITY (MINVALUE -5 START WITH -5), n int)");
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    for part in [
        r#"t.text("cut").null().default_sql("'abcdef'::character varying(3)")"#,
        r#"default("abcdef")"#,
        "(2.7)::integer",
        "timestamp(0) without time zone",
        "SET MINVALUE 7 SET START WITH 7 RESTART",
        "SET MINVALUE -5 SET START WITH -5 RESTART",
    ] {
        assert!(text.contains(part), "no {part} in {text}");
    }
    let columns = db.schema().columns("casts").await.unwrap();
    assert_eq!(columns[0].default_text(), None);
    assert_eq!(columns[1].default_text(), Some("abcdef"));
    assert_eq!(columns[2].default_text(), None);

    up(&db, 2, |s| {
        s.execute("CREATE TABLE loaded (id bigint GENERATED BY DEFAULT AS IDENTITY, n int)");
        s.execute("ALTER TABLE loaded ALTER COLUMN id SET MINVALUE -5 SET START WITH -5 RESTART");
    })
    .await
    .unwrap();
    let insert = "INSERT INTO loaded (n) VALUES (1) RETURNING id";
    let first = raw::query::<(i64,)>(insert).one().on(&db).await.unwrap();
    assert_eq!(first.0, -5);
}

/// A trigger can be off on one partition only, or on there and off on the others.
#[tokio::test]
async fn the_state_of_a_trigger_on_a_partition_is_dumped() {
    let Some((db, _)) = pg_database("mg_dump_partition_trigger").await else {
        return;
    };
    up(&db, 1, |s| {
        s.execute(
            "CREATE FUNCTION touch() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END'",
        );
        s.execute("CREATE TABLE events (n int) PARTITION BY RANGE (n)");
        s.execute("CREATE TABLE events_a PARTITION OF events FOR VALUES FROM (0) TO (10)");
        s.execute("CREATE TABLE events_b PARTITION OF events FOR VALUES FROM (10) TO (20)");
        s.execute(
            "CREATE TRIGGER t_one BEFORE INSERT ON events FOR EACH ROW EXECUTE FUNCTION touch()",
        );
        s.execute(
            "CREATE TRIGGER t_two BEFORE INSERT ON events FOR EACH ROW EXECUTE FUNCTION touch()",
        );
        s.execute("ALTER TABLE events_a DISABLE TRIGGER t_one");
        s.execute("ALTER TABLE events DISABLE TRIGGER t_two");
        s.execute("ALTER TABLE events_b ENABLE ALWAYS TRIGGER t_two");
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    let at = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("no {part} in {text}"))
    };
    let all = at("ALTER TABLE events DISABLE TRIGGER t_two");
    assert!(at("ALTER TABLE ONLY events_a DISABLE TRIGGER t_one") > at("CREATE TRIGGER t_one"));
    assert!(at("ALTER TABLE ONLY events_b ENABLE ALWAYS TRIGGER t_two") > all);
    assert!(at("ATTACH PARTITION events_b") < all);
    assert_eq!(text.matches("ALTER TABLE ONLY events").count(), 2, "{text}");
}

/// SQLite keeps a view whose table is gone, and so does the dump.
#[tokio::test]
async fn a_view_without_its_table_does_not_stop_a_dump() {
    let db = sqlite().await;
    up(&db, 1, |s| {
        s.execute("CREATE TABLE old (n integer)");
        s.execute("CREATE TABLE kept (n integer)");
        s.execute("CREATE VIEW olds AS SELECT n FROM old");
        s.execute("DROP TABLE old");
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    assert!(text.contains(r#""kept""#), "{text}");
    assert!(text.contains(r#""olds""#), "{text}");
}
