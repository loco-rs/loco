//! `inverse_of`: the owner a row read through a relation holds.
use loco_orm::Clause;

use super::support::statements;
use super::*;

#[model(table_name = "people")]
#[has_many(hobbies: Hobby, foreign_key = person_id, inverse_of = person)]
#[has_one(passport: Passport, foreign_key = person_id, inverse_of = person)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

#[model(table_name = "hobbies")]
#[belongs_to(person: Person)]
pub struct Hobby {
    pub id: Id<Hobby>,
    pub person_id: Option<Id<Person>>,
    pub name: String,
}

#[model(table_name = "passports")]
#[belongs_to(person: Person, inverse_of = passport)]
pub struct Passport {
    pub id: Id<Passport>,
    pub person_id: Id<Person>,
}

#[model(table_name = "notes")]
pub struct Remark {
    pub id: Id<Remark>,
    #[polymorphic(Place)]
    pub about: About,
}

#[model(table_name = "places")]
#[has_many(remarks: Remark, as = about)]
pub struct Place {
    pub id: Id<Place>,
    pub name: String,
}

/// Ada paints, Bea sails; chess is nobody's. Each has a passport.
async fn people(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE people (id {key}, name text NOT NULL)"),
            &format!("CREATE TABLE hobbies (id {key}, person_id bigint, name text NOT NULL)"),
            &format!("CREATE TABLE passports (id {key}, person_id bigint NOT NULL)"),
            &format!("CREATE TABLE places (id {key}, name text NOT NULL)"),
            &format!("CREATE TABLE notes (id {key}, about_type text NOT NULL, about_id bigint NOT NULL)"),
            "INSERT INTO people (name) VALUES ('Ada'), ('Bea')",
            "INSERT INTO hobbies (person_id, name) VALUES (1, 'painting'), (2, 'sailing'), (NULL, 'chess')",
            "INSERT INTO passports (person_id) VALUES (1), (2)",
            "INSERT INTO places (name) VALUES ('Here'), ('There')",
            "INSERT INTO notes (about_type, about_id) VALUES ('Place', 1), ('Place', 2)",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// The hobbies `read` answers, each with the person it holds.
macro_rules! held {
    ($read:expr, $db:expr) => {{
        let found = $read.order(Hobby::id).all().on($db).await.unwrap();
        found
            .iter()
            .map(|h| (h.name.clone(), h.person().map(|p| p.name.clone())))
            .collect::<Vec<_>>()
    }};
}

fn pairs(of: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    of.iter()
        .map(|(a, b)| ((*a).to_owned(), b.map(str::to_owned)))
        .collect()
}

/// Rails `BelongsToAssociation#inversable?`: a row holds the record it was read through only when its key names it.
#[tokio::test]
async fn a_row_of_another_owner_does_not_hold_this_one() {
    for db in people("own_qi_wide").await {
        let db = &db;
        let ada = Person::find(1).on(db).await.unwrap();
        let bea = Person::find(2).on(db).await.unwrap();
        let hobbies = || ada.related(Person::hobbies);
        let sent = statements(db);
        assert_eq!(held!(hobbies(), db), pairs(&[("painting", Some("Ada"))]));
        assert_eq!(sent.all().len(), 1, "{:?}", sent.all());
        assert_eq!(
            held!(hobbies().unscope(Clause::Where), db),
            pairs(&[
                ("painting", Some("Ada")),
                ("sailing", Some("Bea")),
                ("chess", None)
            ])
        );
        assert_eq!(
            held!(hobbies().or(bea.related(Person::hobbies)), db),
            pairs(&[("painting", Some("Ada")), ("sailing", Some("Bea"))])
        );
        let first = hobbies()
            .unscope(Clause::Where)
            .order(Hobby::id.desc())
            .filter(Hobby::name.eq("sailing"))
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.person().unwrap().name, "Bea");

        let passports = ada
            .related(Person::passport)
            .unscope(Clause::Where)
            .order(Passport::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let names: Vec<_> = passports.iter().map(|p| p.person().name.clone()).collect();
        assert_eq!(names, ["Ada", "Bea"]);
        let passport = Passport::find(1).on(db).await.unwrap();
        let everyone = passport
            .related(Passport::person)
            .unscope(Clause::Where)
            .order(Person::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let ids: Vec<_> = everyone
            .iter()
            .map(|p| p.passport().map(|p| *p.id.get()))
            .collect();
        assert_eq!(ids, [Some(1), Some(2)]);
    }
}

/// `with_owner` hands over the record that is asked for, and only to its own rows.
#[tokio::test]
async fn with_owner_is_for_the_owners_rows() {
    for db in people("own_qi_owner").await {
        let db = &db;
        let ada = Person::find(1).on(db).await.unwrap();
        let all = Hobby::query().with_owner(Hobby::person, &ada);
        assert_eq!(
            held!(all, db),
            pairs(&[
                ("painting", Some("Ada")),
                ("sailing", Some("Bea")),
                ("chess", None)
            ])
        );
    }
}

/// The same through a polymorphic reference.
#[tokio::test]
async fn a_polymorphic_row_of_another_owner_does_not_hold_this_one() {
    for db in people("own_qi_morph").await {
        let db = &db;
        let here = Place::find(1).on(db).await.unwrap();
        let all = here
            .related(Place::remarks)
            .unscope(Clause::Where)
            .order(Remark::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let names: Vec<_> = all
            .iter()
            .map(|remark| match remark.about() {
                AboutRecord::Place(place) => place.name.clone(),
            })
            .collect();
        assert_eq!(names, ["Here", "There"]);
    }
}
