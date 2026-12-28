//! `Tracked::change`: a stored record changed in place is saved.
use loco_orm::types::Json;
use loco_orm::write::tracked::Tracked;
use loco_orm::Key;

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Options {
    pub size: i64,
}

fn trimmed(value: String) -> String {
    value.trim().to_owned()
}

#[model(table_name = "own_in_place")]
pub struct Item {
    pub id: Id<Item>,
    #[column(normalize = trimmed)]
    #[validate(length(maximum = 5))]
    pub name: String,
    pub note: String,
    pub options: Option<Json<Options>>,
    #[transient]
    pub seen: Option<bool>,
}

const SIZE: Key<Item, Options, i64> = Key::new(Item::options, |options| options.size);

#[tokio::test]
async fn a_record_changed_in_place_is_saved() {
    for options in targets("own_in_place").await {
        let db = Db::connect_with(options).await.unwrap();
        let json = if db.dialect() == loco_orm::Dialect::Postgres {
            "jsonb"
        } else {
            "text"
        };
        run(&db, &format!("CREATE TABLE own_in_place (id bigint PRIMARY KEY, name text NOT NULL, note text NOT NULL, options {json})")).await;
        run(
            &db,
            r#"INSERT INTO own_in_place VALUES (1, 'a', 'n', '{"size":1}')"#,
        )
        .await;

        let mut item = Tracked::new(Item::find(1).on(&db).await.unwrap());
        assert!(item.change().changes().is_empty());
        item.seen = Some(true);
        assert!(item.change().changes().is_empty(), "it has no column");

        item.name.push_str("bc  ");
        item.options.as_mut().unwrap().0.size = 2;
        let change = item.change();
        assert_eq!(change.attribute_change_key(SIZE), Some((1, 2)));
        assert!(!change.will_save_change_to(Item::note));
        // Another process writes a column that did not change here: it is left alone.
        run(&db, "UPDATE own_in_place SET note = 'theirs'").await;
        change.update().on(&db).await.unwrap();
        let stored = Item::find(1).on(&db).await.unwrap();
        assert_eq!(
            (stored.name.as_str(), stored.note.as_str()),
            ("abc", "theirs"),
            "normalized"
        );
        assert_eq!(stored.options.unwrap().0.size, 2);

        // The rules see the change.
        item.name = "too long".to_owned();
        let refused = item.change().update().on(&db).await;
        assert!(
            matches!(refused, Err(loco_orm::Error::Validation(_))),
            "{refused:?}"
        );
        db.close().await;
    }
}
