//! Rules of a subtype of a single-table family.
use super::*;
use loco_orm::raw;

#[db_enum]
pub enum Kind {
    #[stored("Hound")]
    Hound,
    #[stored("Mutt")]
    Mutt,
}

#[model(table_name = "beasts", sti(column = kind))]
pub struct Beast {
    pub id: Id<Beast>,
    pub kind: Option<Kind>,
    #[validate(uniqueness)]
    pub name: String,
}

#[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Hound], within = [Beast]))]
pub struct Hound {
    pub id: Id<Hound>,
    pub kind: Kind,
    #[validate(uniqueness)]
    pub name: String,
}

#[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Beast]))]
pub struct Mutt {
    pub id: Id<Mutt>,
    pub kind: Kind,
    #[validate(uniqueness(within = Mutt))]
    pub name: String,
}

/// A family whose base has no rule: each type's rule is its own, and `Puppy` repeats the one of `Dog`.
#[model(table_name = "beasts", sti(column = kind))]
pub struct Animal {
    pub id: Id<Animal>,
    pub kind: Option<Kind>,
    pub name: String,
}

#[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Hound, Kind::Mutt], within = [Animal]))]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: Kind,
    #[validate(uniqueness)]
    pub name: String,
}

#[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Animal, Dog]))]
pub struct Puppy {
    pub id: Id<Puppy>,
    pub kind: Kind,
    #[validate(uniqueness(message = "is a dog already"))]
    pub name: String,
}

#[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Animal, Dog]))]
pub struct Cased {
    pub id: Id<Cased>,
    pub kind: Kind,
    #[validate(uniqueness(case_insensitive))]
    pub name: String,
}

async fn beasts(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        run(
            &db,
            &format!("CREATE TABLE beasts (id {key}, kind text, name text NOT NULL)"),
        )
        .await;
        run(
            &db,
            "INSERT INTO beasts (kind, name) VALUES ('Mutt', 'Rex'), ('Hound', 'Ada'), (NULL, 'Bo')",
        )
        .await;
        out.push(db);
    }
    out
}

fn taken<T: std::fmt::Debug>(written: Result<T>) -> bool {
    match written {
        Ok(_) => false,
        Err(refused @ Error::Validation(_)) => {
            let text = refused.to_string();
            assert!(text.contains("Name has already been taken"), "{text}");
            true
        }
        Err(other) => panic!("{other:?}"),
    }
}

/// Rails looks for the value from the class that declares the rule. A type that repeats the rule of a type above it
/// has that type's rule, unless it says where to look.
#[tokio::test]
async fn a_repeated_uniqueness_belongs_to_the_type_above() {
    for db in beasts("own_qf_unique").await {
        let db = &db;
        for name in ["Rex", "Ada", "Bo"] {
            let beast = Beast::new().set(Beast::name, name);
            assert!(taken(beast.create().on(db).await), "{name}");
            let hound = Hound::new().set(Hound::name, name);
            assert!(taken(hound.create().on(db).await), "{name}");
            // `within = Mutt`: its own rows alone.
            let mutt = Mutt::new().set(Mutt::name, name);
            assert_eq!(
                taken(mutt.validate_with().on(db).await),
                name == "Rex",
                "{name}"
            );
        }
        let kit = Hound::new().set(Hound::name, "Kit").create().on(db).await;
        let kit = kit.unwrap();
        kit.valid().on(db).await.unwrap();
        assert!(taken(
            kit.change().set(Hound::name, "Bo").update().on(db).await
        ));
    }
}

/// A rule no type above has is the type's own; another rule on the same column is another rule.
#[tokio::test]
async fn a_subtypes_own_uniqueness_is_among_its_rows() {
    for db in beasts("own_qf_own").await {
        let db = &db;
        for (name, of_dogs, of_mutts) in [
            ("Rex", true, true),
            ("Ada", true, false),
            ("Bo", false, false),
        ] {
            let dog = Dog::new().set(Dog::name, name).set(Dog::kind, Kind::Hound);
            assert_eq!(taken(dog.validate_with().on(db).await), of_dogs, "{name}");
            let puppy = Puppy::new().set(Puppy::name, name);
            assert_eq!(
                puppy.validate_with().on(db).await.is_err(),
                of_dogs,
                "{name}"
            );
            let cased = Cased::new().set(Cased::name, name);
            assert_eq!(
                taken(cased.validate_with().on(db).await),
                of_mutts,
                "{name}"
            );
        }
    }
}

/// Rails reads a row whose type is blank as the base class, as it does one without a type.
#[tokio::test]
async fn a_row_of_a_blank_type_is_the_bases() {
    for db in beasts("own_qf_blank").await {
        let db = &db;
        run(
            db,
            "INSERT INTO beasts (kind, name) VALUES ('', 'Zed'), ('  ', 'Zoe')",
        )
        .await;
        for name in ["Zed", "Zoe"] {
            let beast = Beast::find_by(Beast::name.eq(name))
                .on(db)
                .await
                .unwrap()
                .unwrap();
            assert!(beast.kind.is_none());
            // Written back, the stored text stays.
            beast
                .change()
                .set(Beast::name, format!("{name}!"))
                .update()
                .on(db)
                .await
                .unwrap();
        }
        let sql = "SELECT kind FROM beasts WHERE name LIKE 'Z%' ORDER BY name";
        let kinds = raw::query::<(String,)>(sql).all().on(db).await.unwrap();
        assert_eq!(kinds, [(String::new(),), ("  ".to_owned(),)]);

        run(db, "INSERT INTO beasts (kind, name) VALUES ('Cat', 'Tom')").await;
        let unknown = Beast::find_by(Beast::name.eq("Tom"))
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(unknown, Error::Decode { .. }), "{unknown:?}");
    }
}
