//! The callbacks that get the database: `validate_in` and `after_validation_in` of a model, and
//! `before_add_in`, `after_add_in`, `before_remove_in`, `after_remove_in` of a collection.

use std::sync::{Arc, Mutex};

use super::common::{pg, sqlite};
use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use loco_orm::write::{Member, Owner};
use loco_orm::{raw, Db, Destroy, Dialect, Error, Graph, Op};

// ---- validation ---------------------------------------------------------------------------------

#[model(table_name = "hwd_writers")]
pub struct Writer {
    pub id: Id<Writer>,
    pub active: bool,
}

#[model(table_name = "hwd_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub text: String,
}

#[model(table_name = "hwd_articles", callbacks)]
pub struct Article {
    pub id: Id<Article>,
    pub writer_id: Id<Writer>,
    #[validate(length(maximum = 5))]
    pub title: String,
    pub checked: Option<String>,
}

impl Callbacks for Article {
    async fn validate_in<E: Primary>(
        draft: &Draft<'_, Self>,
        errors: &mut ValidationErrors,
        db: &E,
    ) -> Result<()> {
        if draft.get(Self::title).as_deref() == Some("note") {
            Note::new()
                .set(Note::text, "checked")
                .create()
                .on(db)
                .await?;
        }
        let writer = draft.current(Self::writer_id);
        let active = match writer {
            Some(id) => {
                Writer::filter(Writer::id.eq(id) & Writer::active.eq(true))
                    .exists()
                    .on(db)
                    .await?
            }
            None => false,
        };
        if !active {
            errors.add(Self::writer_id, "is not active");
        }
        Ok(())
    }

    async fn after_validation_in<E: Primary>(draft: &mut Draft<'_, Self>, db: &E) -> Result<()> {
        if draft.get(Self::title).as_deref() == Some("halt") {
            return Err(Error::aborted::<Self>(Op::Create));
        }
        let writers = Writer::count().on(db).await?;
        draft.set(Self::checked, format!("among {writers}"));
        Ok(())
    }
}

/// A model whose callbacks need no database.
#[model(table_name = "hwd_notes", callbacks)]
pub struct Plain {
    pub id: Id<Plain>,
    pub text: String,
}
impl Callbacks for Plain {}

// ---- collections --------------------------------------------------------------------------------

async fn noted<E: Primary>(
    point: &str,
    owner: Owner<'_, Team>,
    name: Option<String>,
    db: &E,
) -> Result<()> {
    let team = owner.stored().expect("the owner is stored").name.clone();
    let name = name.unwrap_or_default();
    Note::new()
        .set(Note::text, format!("{point} {team} {name}"))
        .create()
        .on(db)
        .await?;
    if name == point {
        return Err(Error::aborted::<Team>(Op::Update));
    }
    Ok(())
}

macro_rules! note {
    ($($name:ident, $target:ident, $point:literal;)+) => {$(
        async fn $name<E: Primary>(
            owner: Owner<'_, Team>,
            member: Member<'_, $target>,
            db: &E,
        ) -> Result<()> {
            let name = match member {
                Member::New(values) => values.get($target::name),
                Member::Stored(row) => Some(row.name.clone()),
            };
            noted($point, owner, name, db).await
        }
    )+};
}
note! {
    player_adding, Player, "adding";
    player_added, Player, "added";
    player_removing, Player, "removing";
    player_removed, Player, "removed";
    tag_adding, Tag, "adding";
    tag_added, Tag, "added";
    tag_removing, Tag, "removing";
    tag_removed, Tag, "removed";
}

#[model(table_name = "hwd_teams")]
#[has_many(
    players: Player,
    nested(allow_destroy),
    before_add_in = player_adding,
    after_add_in = player_added,
    before_remove_in = player_removing,
    after_remove_in = player_removed
)]
#[has_many(taggings: Tagging)]
#[has_many(
    tags: Tag,
    through = taggings,
    source = tag,
    autosave,
    before_add_in = tag_adding,
    after_add_in = tag_added,
    before_remove_in = tag_removing,
    after_remove_in = tag_removed
)]
#[has_and_belongs_to_many(
    labels: Tag,
    join_table = "hwd_tags_teams",
    autosave,
    before_add_in = tag_adding,
    after_add_in = tag_added,
    before_remove_in = tag_removing,
    after_remove_in = tag_removed
)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model(table_name = "hwd_players", params)]
#[belongs_to(team: Team, optional)]
pub struct Player {
    pub id: Id<Player>,
    pub name: String,
}

#[model(table_name = "hwd_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "hwd_taggings")]
#[belongs_to(team: Team, optional)]
#[belongs_to(tag: Tag, optional)]
pub struct Tagging {
    pub id: Id<Tagging>,
}

// ---- databases ----------------------------------------------------------------------------------

async fn tables(db: &Db) {
    let pk = if db.dialect() == Dialect::Sqlite {
        "INTEGER PRIMARY KEY"
    } else {
        "bigserial PRIMARY KEY"
    };
    for sql in [
        format!("CREATE TABLE hwd_writers (id {pk}, active boolean NOT NULL)"),
        format!("CREATE TABLE hwd_notes (id {pk}, text text NOT NULL)"),
        format!(
            "CREATE TABLE hwd_articles (id {pk}, writer_id bigint NOT NULL, title text NOT NULL, \
             checked text, CONSTRAINT hwd_title CHECK (title <> 'note'))"
        ),
        format!("CREATE TABLE hwd_teams (id {pk}, name text NOT NULL)"),
        format!("CREATE TABLE hwd_players (id {pk}, name text NOT NULL, team_id bigint)"),
        format!("CREATE TABLE hwd_tags (id {pk}, name text NOT NULL)"),
        format!("CREATE TABLE hwd_taggings (id {pk}, team_id bigint, tag_id bigint)"),
        "CREATE TABLE hwd_tags_teams (team_id bigint, tag_id bigint)".to_owned(),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut all = vec![sqlite().await];
    all.extend(pg(name).await);
    for db in &all {
        tables(db).await;
    }
    all
}

/// The notes written since the last call.
async fn notes(db: &Db) -> Vec<String> {
    let rows = Note::query().order(Note::id).all().on(db).await.unwrap();
    raw::execute("DELETE FROM hwd_notes")
        .run()
        .on(db)
        .await
        .unwrap();
    rows.into_iter().map(|n| n.text).collect()
}

async fn writer(db: &Db, active: bool) -> Writer {
    Writer::new()
        .set(Writer::active, active)
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn write(db: &Db, writer: &Writer, title: &str) -> Result<Article> {
    Article::new()
        .set(Article::writer_id, writer.id)
        .set(Article::title, title)
        .create()
        .on(db)
        .await
}

#[tokio::test]
async fn a_rule_reads_the_database() {
    for db in &databases("hwd_rule").await {
        let (on, off) = (writer(db, true).await, writer(db, false).await);
        let stored = write(db, &on, "a").await.unwrap();
        assert_eq!(stored.checked.as_deref(), Some("among 2"));

        // With the declared rules, in one answer.
        let error = write(db, &off, "too long").await.unwrap_err();
        let errors = error.validation().unwrap();
        assert_eq!(
            errors.full_messages(),
            [
                "Title is too long (maximum is 5 characters)",
                "Writer is not active"
            ]
        );
        let error = stored
            .change()
            .set(Article::writer_id, off.id)
            .update()
            .on(db)
            .await
            .unwrap_err();
        assert!(error.validation().is_some(), "{error:?}");
        let changed = stored
            .change()
            .set(Article::title, "b")
            .update()
            .on(db)
            .await
            .unwrap();
        assert_eq!(changed.title, "b");

        // `after_validation` that aborts leaves the record invalid with no message, as in Rails.
        let error = write(db, &on, "halt").await.unwrap_err();
        assert!(error.validation().unwrap().is_empty(), "{error:?}");

        // Neither runs for a write without its validation.
        let raw = Article::new()
            .set(Article::writer_id, off.id)
            .set(Article::title, "raw")
            .skip_validation()
            .create()
            .on(db)
            .await
            .unwrap();
        assert_eq!(raw.checked, None);
        assert_eq!(Article::count().on(db).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn what_a_rule_writes_goes_with_a_refused_insert() {
    for db in &databases("hwd_undone").await {
        let on = writer(db, true).await;
        write(db, &on, "a").await.unwrap();
        // The `CHECK` of the table refuses the row.
        assert!(write(db, &on, "note").await.is_err());
        assert_eq!(notes(db).await, [""; 0]);
    }
}

#[tokio::test]
async fn a_first_write_without_validation_does_not_cost_a_model_its_single_statement() {
    for db in &databases("hwd_probe").await {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        db.on_statement(move |event| log.lock().unwrap().push(event.sql().to_owned()));
        let row = || Plain::new().set(Plain::text, "p");
        row().skip_validation().create().on(db).await.unwrap();
        row().create().on(db).await.unwrap();
        seen.lock().unwrap().clear();
        row().create().on(db).await.unwrap();
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 1, "{seen:?}");
    }
}

#[tokio::test]
async fn a_has_many_hands_its_callbacks_the_database() {
    for db in &databases("hwd_many").await {
        let team = team(db).await;
        let players = team.assoc(Team::players);
        let player = |name: &str| Player::new().set(Player::name, name);
        let a = players.create(player("a")).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t a", "added t a"]);
        let b = player("b").create().on(db).await.unwrap();
        let b = players.push(&b).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t b", "added t b"]);
        players.delete(&a).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["removing t a", "removed t a"]);
        let a = a.reload().on(db).await.unwrap();
        players.replace(&[a]).on(db).await.unwrap();
        assert_eq!(
            notes(db).await,
            ["removing t b", "removed t b", "adding t a", "added t a"]
        );
        drop(b);
        players.destroy_all().on(db).await.unwrap();
        assert_eq!(notes(db).await, ["removing t a", "removed t a"]);

        // One that fails takes back its own writes and the record.
        for name in ["adding", "added"] {
            let error = players.create(player(name)).on(db).await.unwrap_err();
            assert!(matches!(error, Error::Aborted { .. }), "{error:?}");
        }
        assert_eq!(notes(db).await, [""; 0]);
        let left = team.related(Team::players).count().on(db).await.unwrap();
        assert_eq!(left, 0);
    }
}

#[tokio::test]
async fn a_graph_hands_them_the_database_when_it_is_saved() {
    for db in &databases("hwd_graph").await {
        let player = |name: &str| Player::new().set(Player::name, name);
        let tag = |name: &str| Tag::new().set(Tag::name, name);
        // A new owner: it is stored by the time they run.
        let team = Graph::create(Team::new().set(Team::name, "n"))
            .has_many(Team::players, player("a"))
            .through(Team::tags, tag("b"))
            .habtm(Team::labels, tag("c"))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            notes(db).await,
            [
                "adding n a",
                "added n a",
                "adding n b",
                "added n b",
                "adding n c",
                "added n c"
            ]
        );
        let a = team
            .related(Team::players)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        let entries: Vec<PlayerParams> = serde_json::from_str(&format!(
            r#"[{{"name": "d"}}, {{"id": {}, "_destroy": true}}]"#,
            a.id
        ))
        .unwrap();
        Graph::of(&team)
            .nested(Team::players, entries)
            .save()
            .on(db)
            .await
            .unwrap();
        let mut got = notes(db).await;
        got.sort();
        assert_eq!(got, ["added n d", "adding n d"]);
        let b = team
            .related(Team::tags)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        Graph::of(&team)
            .through(Team::tags, Destroy(b))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(notes(db).await, ["removing n b", "removed n b"]);
    }
}

#[tokio::test]
async fn a_through_and_a_habtm_hand_them_the_database() {
    for db in &databases("hwd_through").await {
        let team = team(db).await;
        let tag = |name: &str| Tag::new().set(Tag::name, name);
        let tags = team.assoc(Team::tags);
        let a = tags.create(tag("a")).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t a", "added t a"]);
        let b = tag("b").create().on(db).await.unwrap();
        tags.push(&b).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t b", "added t b"]);
        tags.delete(&a).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["removing t a", "removed t a"]);
        tags.replace(std::slice::from_ref(&a)).on(db).await.unwrap();
        let mut got = notes(db).await;
        got.sort();
        assert_eq!(
            got,
            ["added t a", "adding t a", "removed t b", "removing t b"]
        );

        let stop = tag("added").create().on(db).await.unwrap();
        assert!(tags.push(&stop).on(db).await.is_err());
        assert_eq!(notes(db).await, [""; 0]);
        assert_eq!(Tagging::count().on(db).await.unwrap(), 1);

        let labels = team.assoc(Team::labels);
        labels.push(&a).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t a", "added t a"]);
        assert!(labels.push(&stop).on(db).await.is_err());
        assert_eq!(notes(db).await, [""; 0]);
        labels.delete(&a).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["removing t a", "removed t a"]);
        labels.create(tag("c")).on(db).await.unwrap();
        assert_eq!(notes(db).await, ["adding t c", "added t c"]);
        // Made through the relation's query, as `team.labels.create(..)`.
        team.related(Team::labels)
            .create(tag("d"))
            .on(db)
            .await
            .unwrap();
        assert_eq!(notes(db).await, ["adding t d", "added t d"]);
    }
}

async fn team(db: &Db) -> Team {
    Team::new()
        .set(Team::name, "t")
        .create()
        .on(db)
        .await
        .unwrap()
}
