//! `as_json` key order. `only` lists the keys in the order it names them; without `only` the keys
//! follow the model's columns; an included relation comes after the columns, in the order `include` names them.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::serializable::from_json;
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

fn owner() -> Owner {
    Owner {
        id: Id::new(1),
        name: "ann".into(),
        age: 30,
    }
}

#[test]
fn a_hash_and_a_value_carry_what_the_text_does() {
    let owner = owner();
    let json = Serializable::new(&owner)
        .only(Owner::name)
        .computed("adult", |o| o.age >= 18)
        .root("person");
    let hash = json.serializable_hash().unwrap();
    assert_eq!(hash.keys().collect::<Vec<_>>(), ["name", "adult"]);
    let text = json.to_json().unwrap();
    assert_eq!(text, r#"{"person":{"name":"ann","adult":true}}"#);
    assert_eq!(json.as_json().unwrap().to_string(), text);
    assert_eq!(serde_json::to_string(&json).unwrap(), text);
}

#[test]
fn no_columns_leaves_the_computed_keys() {
    let owner = owner();
    let json = Serializable::new(&owner)
        .no_columns()
        .computed("label", |_| "owner");
    assert_eq!(json.to_json().unwrap(), r#"{"label":"owner"}"#);
}

#[test]
fn a_record_is_read_from_json_with_and_without_a_root() {
    let bare = r#"{"id":1,"name":"ann","age":30}"#;
    let read: Owner = from_json(bare, false).unwrap();
    assert_eq!((read.name.as_str(), read.age), ("ann", 30));
    let read: Owner = from_json(&format!(r#"{{"owner":{bare}}}"#), true).unwrap();
    assert_eq!(read.age, 30);
    for (text, root) in [
        ("not json", false),
        ("[]", true),
        ("{}", true),
        (bare, true),
    ] {
        let refused = from_json::<Owner>(text, root).map(|o| o.name).unwrap_err();
        assert!(matches!(refused, loco_orm::Error::Decode { .. }), "{text}");
    }
}

#[test]
fn errors_are_grouped_by_attribute() {
    let mut errors = loco_orm::error::ValidationErrors::new();
    errors.add(Owner::name, "can't be blank");
    errors.add(Owner::age, "is too low");
    errors.add(Owner::name, "is too short");
    assert_eq!(
        serde_json::to_string(&errors).unwrap(),
        r#"{"name":["can't be blank","is too short"],"age":["is too low"]}"#
    );
}
