//! D2701: `as_json` key order. `only` lists the keys in the order it names them; without `only` the keys
//! follow the model's columns; an included relation comes after the columns, in the order `include` names them.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Serializable, Spec};

#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "d2701_owners")]
#[has_many(pets: Pet)]
#[has_many(toys: Toy)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub age: i32,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "d2701_pets")]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Id<Owner>,
    pub name: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "d2701_toys")]
pub struct Toy {
    pub id: Id<Toy>,
    pub owner_id: Id<Owner>,
    pub kind: String,
}

fn keys(text: &str) -> Vec<String> {
    use serde::de::{IgnoredAny, MapAccess, Visitor};
    struct K(Vec<String>);
    impl<'de> serde::Deserialize<'de> for K {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = K;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("object")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<K, A::Error> {
                    let mut out = Vec::new();
                    while let Some(k) = m.next_key::<String>()? {
                        m.next_value::<IgnoredAny>()?;
                        out.push(k);
                    }
                    Ok(K(out))
                }
            }
            d.deserialize_map(V)
        }
    }
    serde_json::from_str::<K>(text).unwrap().0
}

#[tokio::test]
async fn keys_follow_only_then_columns_then_includes() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE d2701_owners (id INTEGER PRIMARY KEY, name TEXT NOT NULL, age INTEGER NOT NULL)",
        "CREATE TABLE d2701_pets (id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, name TEXT NOT NULL)",
        "CREATE TABLE d2701_toys (id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, kind TEXT NOT NULL)",
        "INSERT INTO d2701_owners VALUES (1, 'ann', 30)",
        "INSERT INTO d2701_pets VALUES (1, 1, 'rex')",
        "INSERT INTO d2701_toys VALUES (1, 1, 'ball')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let owner = Owner::query()
        .includes(Owner::pets)
        .includes(Owner::toys)
        .find(Id::new(1))
        .on(&db)
        .await
        .unwrap();
    let all = Serializable::<_, Owner>::of(&owner).to_json().unwrap();
    assert_eq!(keys(&all)[..3], ["id", "name", "age"]);
    let only = Serializable::<_, Owner>::of(&owner)
        .only(Owner::age)
        .only(Owner::id)
        .to_json()
        .unwrap();
    assert_eq!(keys(&only), ["age", "id"]);
    let nested = Serializable::<_, Owner>::of(&owner)
        .only(Owner::name)
        .include(Owner::toys, Spec::new().only(Toy::kind).only(Toy::id))
        .include(Owner::pets, Spec::new())
        .to_json()
        .unwrap();
    assert_eq!(keys(&nested), ["name", "toys", "pets"], "{nested}");
    assert!(
        nested.contains(r#""toys":[{"kind":"ball","id":1}]"#),
        "{nested}"
    );
}
