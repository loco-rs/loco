//! A model's own `Inspect` and its `filter_attributes` hold for every text of a record: stored, new,
//! or partly read, through `inspect`, `pretty_print` and `Debug`.
use super::*;
use loco_orm::filter::AttrFilter;
use loco_orm::{ColumnRef, NewRow};

/// Rails `def inspect = "#<User #{name}>"`.
#[model(table_name = "own_insp_users", inspect)]
pub struct Whole {
    pub id: Id<Whole>,
    pub name: String,
    pub token: Option<String>,
}

impl Inspect for Whole {
    fn inspect_override(&self) -> Option<String> {
        Some(format!("#<User {}>", self.name))
    }
}

/// Rails `def attribute_for_inspect(name) = name == "token" ? "***" : super`.
#[model(table_name = "own_insp_users", inspect)]
pub struct Part {
    pub id: Id<Part>,
    pub name: String,
    pub token: Option<String>,
}

impl Inspect for Part {
    fn inspect_attribute(&self, column: ColumnRef<Self>, shown: String) -> String {
        if column.is(Part::token) && self.token.is_some() {
            "***".to_owned()
        } else {
            shown
        }
    }
}

/// An override written over `Debug`.
#[model(table_name = "own_insp_users", inspect)]
pub struct Echo {
    pub id: Id<Echo>,
    pub name: String,
    pub token: Option<String>,
}

impl Inspect for Echo {
    fn inspect_override(&self) -> Option<String> {
        Some(format!("{self:?}").replace("s3cret", "***"))
    }
}

/// A new record of this model cannot be handed to its `Inspect`: `kind` has no blank value.
#[model(table_name = "own_insp_users", inspect)]
pub struct Kinded {
    pub id: Id<Kinded>,
    #[column(name = "name")]
    pub kind: Kind,
    pub token: Option<String>,
}

#[db_enum]
pub enum Kind {
    Admin,
}

impl Inspect for Kinded {
    fn inspect_override(&self) -> Option<String> {
        Some("#<Kinded>".to_owned())
    }
}

/// A reference to one of several models is handed over as well.
#[model(table_name = "own_insp_notes", inspect)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
    #[polymorphic(Whole, Part)]
    pub about: Option<About>,
}

impl Inspect for Note {
    fn inspect_override(&self) -> Option<String> {
        Some(format!("#<Note {} {}>", self.body, self.about.is_some()))
    }
}

#[model(table_name = "own_insp_users", filter_attributes = [AttrFilter::name_contains("token")])]
pub struct Filtered {
    pub id: Id<Filtered>,
    pub name: String,
    pub token: Option<String>,
}

async fn tables(name: &str) -> Vec<Db> {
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
            &format!("CREATE TABLE own_insp_users (id {key}, name text NOT NULL, token text)"),
        )
        .await;
        run(
            &db,
            "INSERT INTO own_insp_users (name, token) VALUES ('Ann', 's3cret')",
        )
        .await;
        out.push(db);
    }
    out
}

#[tokio::test]
async fn a_new_record_prints_the_models_own_text() {
    for db in tables("insp_whole").await {
        let new = Whole::new()
            .set(Whole::name, "Ann")
            .set(Whole::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        assert_eq!(new.inspect(), "#<User Ann>");
        assert_eq!(new.pretty_print(), "#<User Ann>\n");
        assert_eq!(format!("{new:?}"), "Unsaved(#<User Ann>)");
        // Rails' `full_inspect` does not go through `inspect`.
        assert_eq!(
            new.full_inspect(),
            "#<Whole id: nil, name: \"Ann\", token: \"s3cret\">"
        );
        // A required column that nothing set.
        let blank = Whole::new()
            .set(Whole::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        assert_eq!(blank.inspect(), "#<User >");
    }
}

#[tokio::test]
async fn a_new_record_prints_the_models_own_attribute_texts() {
    for db in tables("insp_part").await {
        let new = Part::new()
            .set(Part::name, "Ann")
            .set(Part::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        let text = "#<Part id: nil, name: \"Ann\", token: ***>";
        assert_eq!(new.inspect(), text);
        assert_eq!(new.full_inspect(), text);
        assert!(new.pretty_print().ends_with(" token: ***>\n"));
        assert_eq!(new.attribute_inspect(Part::token), "***");
        assert_eq!(new.attribute_inspect(Part::name), "\"Ann\"");
        assert_eq!(new.attribute_inspect(Part::id), "nil");
        assert_eq!(format!("{new:?}"), format!("Unsaved({text})"));
    }
}

#[tokio::test]
async fn a_new_record_the_model_cannot_be_handed_hides_its_values() {
    for db in tables("insp_kinded").await {
        let new = Kinded::new()
            .set(Kinded::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        assert_eq!(
            new.inspect(),
            "#<Kinded id: nil, name: nil, token: [FILTERED]>"
        );
        assert!(!format!("{new:?}").contains("s3cret"));
        assert_eq!(new.attribute_inspect(Kinded::token), "[FILTERED]");
        let whole = Kinded::new()
            .set(Kinded::kind, Kind::Admin)
            .set(Kinded::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        assert_eq!(whole.inspect(), "#<Kinded>");
    }
}

#[tokio::test]
async fn a_new_record_with_a_polymorphic_reference_prints_the_models_own_text() {
    for db in tables("insp_note").await {
        let new = Note::new().set(Note::body, "Hi");
        let alone = new.clone().unsaved(&db).await.unwrap();
        assert_eq!(alone.inspect(), "#<Note Hi false>");
        let part = Part::find(1).on(&db).await.unwrap();
        let about = new.set(Note::about, part.id).unsaved(&db).await.unwrap();
        assert_eq!(about.inspect(), "#<Note Hi true>");
    }
}

#[tokio::test]
async fn a_partly_read_record_prints_the_models_own_text() {
    for db in tables("insp_partial").await {
        let row = Whole::query()
            .select_partial((Whole::name, Whole::token))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.inspect(), "#<User Ann>");
        assert_eq!(row.pretty_print(), "#<User Ann>\n");
        assert_eq!(format!("{row:?}"), "Partial(#<User Ann>)");
        let row = Part::query()
            .select_partial((Part::id, Part::token))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.inspect(), "#<Part id: 1, token: ***>");
        assert_eq!(row.full_inspect(), "#<Part id: 1, token: ***>");
        assert_eq!(format!("{row:?}"), "Partial(#<Part id: 1, token: ***>)");
    }
}

#[tokio::test]
async fn debug_of_a_stored_record_prints_the_models_own_text() {
    for db in tables("insp_debug").await {
        let whole = Whole::find(1).on(&db).await.unwrap();
        assert_eq!(format!("{whole:?}"), "#<User Ann>");
        assert_eq!(format!("{:?}", Some(&whole)), "Some(#<User Ann>)");
        let part = Part::find(1).on(&db).await.unwrap();
        assert_eq!(
            format!("{part:?}"),
            "#<Part id: 1, name: \"Ann\", token: ***>"
        );
        // An override over `Debug` sees the plain one.
        let echo = Echo::find(1).on(&db).await.unwrap();
        let text = "Echo { id: Id(1), name: \"Ann\", token: Some(\"***\") }";
        assert_eq!(echo.inspect(), text);
        assert_eq!(format!("{echo:?}"), text);
    }
}

#[tokio::test]
async fn debug_of_a_new_or_changed_record_filters_its_columns() {
    for db in tables("insp_filter").await {
        let new = Filtered::new()
            .set(Filtered::name, "Ann")
            .set(Filtered::token, "s3cret")
            .unsaved(&db)
            .await
            .unwrap();
        assert_eq!(
            format!("{new:?}"),
            "Unsaved(#<Filtered id: nil, name: \"Ann\", token: [FILTERED]>)"
        );
        let row = Filtered::query()
            .select_partial((Filtered::name, Filtered::token))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            format!("{row:?}"),
            "Partial(#<Filtered name: \"Ann\", token: [FILTERED], id: nil>)"
        );
        let user = Filtered::find(1).on(&db).await.unwrap();
        let changes = user
            .change()
            .set(Filtered::name, "Bea")
            .set(Filtered::token, "other");
        assert_eq!(
            format!("{:?}", changes.changes()),
            "[name: Text(\"Ann\") -> Text(\"Bea\"), token: [FILTERED] -> [FILTERED]]"
        );
    }
}
