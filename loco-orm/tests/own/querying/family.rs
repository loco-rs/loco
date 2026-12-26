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
    #[validate(uniqueness(within = Beast))]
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

/// Rails looks for the value from the class that declares the rule: a subtype's own rule sees its own rows, the
/// base's rule sees them all.
#[tokio::test]
async fn a_subtypes_uniqueness_is_among_its_own_rows() {
    for db in beasts("own_qf_unique").await {
        let db = &db;
        let hound = |name: &str| Hound::new().set(Hound::name, name);
        let rex = hound("Rex").create().on(db).await.unwrap();
        assert!(taken(hound("Rex").create().on(db).await));
        assert!(taken(hound("Ada").create().on(db).await));
        assert!(!taken(hound("Bo").create().on(db).await));
        rex.valid().on(db).await.unwrap();
        assert!(taken(
            rex.change().set(Hound::name, "Ada").update().on(db).await
        ));

        for name in ["Rex", "Ada", "Bo"] {
            let beast = Beast::new().set(Beast::name, name);
            assert!(taken(beast.create().on(db).await), "{name}");
            // `within` gives the rule to the base, as a rule a Rails subclass inherits.
            let mutt = Mutt::new().set(Mutt::name, name);
            assert!(taken(mutt.create().on(db).await), "{name}");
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
