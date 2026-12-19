//! D1903: a `has_many(as = ..)` on an STI subtype reads the polymorphic reference by the base
//! class name (Rails `polymorphic_name` is `base_class.name`): `Dog.toys` asks `owner_type = 'Animal'`.
use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum]
pub enum Kind {
    #[stored("Dog")]
    Dog,
}

#[model(table_name = "d1903_animals", sti(column = kind))]
#[has_many(toys: Toy, as = owner)]
pub struct Animal {
    pub id: Id<Animal>,
    pub kind: Option<Kind>,
    pub name: String,
}

#[model(table_name = "d1903_animals", sti(column = kind, kinds = [Kind::Dog], within = [Animal]))]
#[has_many(toys: Toy, as = owner)]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: Kind,
    pub name: String,
}

#[model(table_name = "d1903_toys")]
pub struct Toy {
    pub id: Id<Toy>,
    pub name: String,
    #[polymorphic(Animal)]
    pub owner: Owner,
}

#[tokio::test]
async fn a_subtype_reads_its_toys_by_the_base_class_name() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE d1903_animals (id INTEGER PRIMARY KEY, kind TEXT, name TEXT NOT NULL)",
        "CREATE TABLE d1903_toys (id INTEGER PRIMARY KEY, name TEXT NOT NULL, owner_type TEXT NOT NULL, owner_id INTEGER NOT NULL)",
        "INSERT INTO d1903_animals VALUES (1, 'Dog', 'rex'), (2, NULL, 'plain')",
        "INSERT INTO d1903_toys VALUES (1, 'ball', 'Animal', 1), (2, 'bone', 'Dog', 1), (3, 'rope', 'Animal', 2)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let rex = Dog::find(Id::new(1)).on(&db).await.unwrap();
    let names: Vec<String> = rex
        .related(Dog::toys)
        .order(Toy::id)
        .all()
        .on(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(
        names,
        ["ball"],
        "owner_type 'Dog' is not the STI base's name"
    );
}
