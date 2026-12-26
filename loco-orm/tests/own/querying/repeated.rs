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
