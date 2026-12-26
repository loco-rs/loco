//! `ids = [3, 3, 4]`: Rails keeps a repeated id where the association can hold a record twice.
use super::*;

#[model(table_name = "racks")]
#[has_many(slots: Slot)]
#[has_many(tools: Tool, through = slots, source = tool)]
#[has_many(own_tools: Tool, foreign_key = rack_id)]
#[has_and_belongs_to_many(marks: Tool, join_table = "racks_tools")]
pub struct Rack {
    pub id: Id<Rack>,
}

#[model(table_name = "slots")]
#[belongs_to(rack: Rack)]
#[belongs_to(tool: Tool)]
pub struct Slot {
    pub id: Id<Slot>,
    pub rack_id: Id<Rack>,
    pub tool_id: Id<Tool>,
}

#[model(table_name = "tools")]
pub struct Tool {
    pub id: Id<Tool>,
    pub rack_id: Option<Id<Rack>>,
}

#[tokio::test]
async fn a_repeated_id_is_a_second_link() {
    for options in targets("own_qrep").await {
        let db = &Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE racks (id {key})"),
            &format!("CREATE TABLE tools (id {key}, rack_id bigint)"),
            &format!(
                "CREATE TABLE slots (id {key}, rack_id bigint NOT NULL, tool_id bigint NOT NULL)"
            ),
            "CREATE TABLE racks_tools (rack_id bigint NOT NULL, tool_id bigint NOT NULL)",
            "INSERT INTO racks VALUES (1)",
            "INSERT INTO tools VALUES (1), (2), (3), (4)",
        ] {
            run(
                db,
                sql.replace("tools VALUES", "tools (id) VALUES").as_str(),
            )
            .await;
        }
        let rack = Rack::find(1).on(db).await.unwrap();
        let ids = |ids: &[i64]| ids.iter().copied().map(Id::<Tool>::new).collect::<Vec<_>>();
        let held = async |sql: &str| {
            let rows = loco_orm::raw::query::<(i64,)>(sql).all().on(db).await;
            rows.unwrap()
                .into_iter()
                .map(|row| row.0)
                .collect::<Vec<_>>()
        };
        let slots = "SELECT tool_id FROM slots ORDER BY tool_id";
        let marks = "SELECT tool_id FROM racks_tools ORDER BY tool_id";
        for (given, twice, once) in [
            (&[3, 3, 4][..], &[3, 3, 4][..], &[3, 4][..]),
            (&[3, 3, 3], &[3, 3, 3], &[3]),
            (&[3], &[3], &[3]),
            (&[1, 1, 2], &[1, 1, 2], &[1, 2]),
            (&[1, 2], &[1, 2], &[1, 2]),
        ] {
            rack.assoc(Rack::tools)
                .set_ids(ids(given))
                .on(db)
                .await
                .unwrap();
            assert_eq!(held(slots).await, twice);
            rack.assoc(Rack::marks)
                .set_ids(ids(given))
                .on(db)
                .await
                .unwrap();
            assert_eq!(held(marks).await, twice);
            rack.assoc(Rack::own_tools)
                .set_ids(ids(given))
                .on(db)
                .await
                .unwrap();
            assert_eq!(
                held("SELECT id FROM tools WHERE rack_id = 1 ORDER BY id").await,
                once
            );
        }
        // The same over a collection that is loaded.
        for given in [&[3, 3, 3][..], &[3], &[3, 4, 4], &[4, 3], &[]] {
            let loaded = rack.related(Rack::tools).all().on(db).await.unwrap();
            let wanted = Tool::filter(Tool::id.in_list(ids(given)));
            let wanted = wanted.all().on(db).await.unwrap();
            let pick = |id: &i64| wanted.iter().find(|t| t.id.get() == id).unwrap().clone();
            let list: Vec<Tool> = given.iter().map(pick).collect();
            let tools = rack.assoc(Rack::tools);
            tools.replace_over(&loaded, &list).on(db).await.unwrap();
            let mut sorted = given.to_vec();
            sorted.sort_unstable();
            assert_eq!(held(slots).await, sorted);
        }
    }
}

/// `eager_load(x)` merged with itself, as Rails keeps a relation once: its columns are selected once, and each of the
/// two reads the same record.
#[tokio::test]
async fn a_relation_loaded_twice_selects_its_columns_once() {
    for options in targets("own_qrep_eager").await {
        let db = &Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE racks (id bigint PRIMARY KEY)",
            "CREATE TABLE tools (id bigint PRIMARY KEY, rack_id bigint)",
            "CREATE TABLE slots (id bigint PRIMARY KEY, rack_id bigint, tool_id bigint)",
            "INSERT INTO racks VALUES (71), (72)",
            "INSERT INTO tools VALUES (81, 71), (82, 72)",
            "INSERT INTO slots VALUES (1, 71, 82), (2, 72, 81)",
        ] {
            run(db, sql).await;
        }
        let one = || Slot::query().eager_load(Slot::rack).eager_load(Slot::tool);
        let (sql, twice) = (one().to_sql(db.dialect()).unwrap(), one().merge(one()));
        assert_eq!(twice.to_sql(db.dialect()).unwrap(), sql);
        let shown = |rows: String| {
            let of = |id: &str| rows.matches(id).count();
            ["71", "72", "81", "82"].map(of)
        };
        let single = one().order(Slot::id.asc()).all().on(db).await.unwrap();
        let double = twice.order(Slot::id.asc()).all().on(db).await.unwrap();
        for (one, two) in single.iter().zip(&double) {
            assert_eq!((one.id, one.tool_id), (two.id, two.tool_id));
            let (one, two) = (shown(format!("{one:?}")), shown(format!("{two:?}")));
            // The slot itself is there once, what it loads twice.
            for (one, two) in one.iter().zip(two) {
                assert_eq!(*one > 0, two > *one, "{one} {two}");
            }
        }
        assert_eq!((single.len(), double.len()), (2, 2));
        db.close().await;
    }
}
