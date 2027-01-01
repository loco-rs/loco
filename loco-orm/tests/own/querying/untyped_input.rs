//! Untyped values, keys of a document and changes in place, from the assignment to the stored row.
use loco_orm::types::{Attr, AttributeInput};
use loco_orm::write::dirty::Writes;
use loco_orm::write::tracked::Tracked;
use loco_orm::zone::{with_zone, TimeZone, Zoned, ZonedTimeOfDayAttr};
use loco_orm::{
    AggregateInfo, CastInput, Composed, ComposedParts, ComposedWrite, Cond, Error, Key, NewRow,
    Part,
};

use super::*;

#[db_enum(int)]
pub enum State {
    Draft = 0,
    Live = 2,
}

#[db_enum(bool)]
pub enum Shown {
    #[stored(true)]
    On,
    #[stored(false)]
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub color: Option<String>,
    pub size: Option<i64>,
}

#[model(table_name = "own_ui_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub views: Option<i32>,
    pub state: Option<State>,
    pub shown: Option<Shown>,
    pub settings: Option<Json<Settings>>,
    pub options: Option<Coded<Yaml<Settings>>>,
    pub day: Option<Date>,
    pub at: Option<NaiveDateTime>,
    pub zoned_at: Option<Zoned>,
    pub clock: Option<Attr<ZonedTimeOfDayAttr>>,
    pub street: Option<String>,
    pub city: Option<String>,
    #[transient]
    pub score: Option<i64>,
}

impl Post {
    pub const COLOR: Key<Self, Settings, Option<String>, Writes> =
        Key::new(Self::settings, |s: &Settings| s.color.clone()).writes(|s, v| s.color = v);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub street: Option<String>,
    pub city: Option<String>,
}
impl Composed<Post> for Address {
    fn matches(&self) -> Cond<Post> {
        Post::street.eq(self.street.clone().unwrap_or_default())
    }
    fn blank() -> Cond<Post> {
        Post::street.is_null()
    }
    fn compose(row: &Post) -> Option<Self> {
        Some(Self {
            street: row.street.clone(),
            city: row.city.clone(),
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Post, Self>("address")
            .map(Post::street, "street")
            .map(Post::city, "city")
    }
}
impl ComposedWrite<Post> for Address {
    fn decompose(&self) -> Vec<Part<Post>> {
        vec![
            Part::opt(Post::street, self.street.clone()),
            Part::opt(Post::city, self.city.clone()),
        ]
    }
}

impl ComposedParts<Post> for Address {
    const PARTS: usize = 2;
    fn from_parts(parts: Vec<Option<String>>) -> Self {
        let mut parts = parts.into_iter();
        Self {
            street: parts.next().flatten(),
            city: parts.next().flatten(),
        }
    }
}

async fn posts(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let sqlite = db.dialect() == Dialect::Sqlite;
        let key = if sqlite {
            "integer PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        let json = if sqlite { "json" } else { "jsonb" };
        run(
            &db,
            &format!(
                "CREATE TABLE own_ui_posts (id {key}, title text, views integer DEFAULT 3, state integer, \
                 shown boolean, settings {json}, options text, day date, at timestamp, zoned_at timestamptz, clock time, street text, city text)"
            ),
        )
        .await;
        out.push(db);
    }
    out
}

#[tokio::test]
async fn an_assigned_value_is_cast_and_kept_as_given() {
    for db in posts("own_ui_assign").await {
        let new = Post::new()
            .assign(Post::title, 12)
            .and_then(|p| p.assign(Post::views, "7 seas"))
            .and_then(|p| p.assign(Post::state, "live"))
            .and_then(|p| p.assign(Post::shown, false))
            .unwrap();
        assert_eq!(new.before_type_cast(Post::views), "7 seas".into());
        assert_eq!(new.attribute(Post::views), Some(7));
        assert!(new.came_from_user(Post::views));
        assert!(!new.came_from_user(Post::day));
        let post = new.create().on(&db).await.unwrap();
        assert_eq!(
            (post.title.as_deref(), post.views, post.state, post.shown),
            (Some("12"), Some(7), Some(State::Live), Some(Shown::Off))
        );

        let change = post.change();
        assert_eq!(change.before_type_cast(Post::state), 2.into());
        assert!(!change.came_from_user(Post::state));
        let change = change.assign(Post::state, 0).unwrap();
        assert_eq!(change.attribute(Post::state), Some(State::Draft));
        assert_eq!(change.before_type_cast(Post::state), 0.into());
        assert!(change.came_from_user(Post::state));
        // What is set later has no earlier input.
        let change = change.set(Post::state, State::Live);
        assert_eq!(change.before_type_cast(Post::state), 2.into());
        for blank in [
            AttributeInput::Nil,
            "".into(),
            "  ".into(),
            AttributeInput::Bool(false),
        ] {
            let change = post.change().assign(Post::state, blank).unwrap();
            assert_eq!(change.attribute(Post::state), None);
        }
    }
}

#[tokio::test]
async fn a_json_scalar_is_assigned_as_the_plain_value() {
    use serde_json::json;
    for db in posts("own_ui_json_scalar").await {
        let new = Post::new()
            .assign(Post::title, json!("Red"))
            .and_then(|p| p.assign(Post::views, json!("7")))
            .and_then(|p| p.assign(Post::state, json!("live")))
            .and_then(|p| p.assign(Post::shown, json!(true)))
            .and_then(|p| p.assign(Post::day, json!("2026-01-02")))
            .and_then(|p| p.assign(Post::city, json!(null)))
            .unwrap();
        let post = new.create().on(&db).await.unwrap();
        assert_eq!(
            (post.title.as_deref(), post.views, post.state, post.shown),
            (Some("Red"), Some(7), Some(State::Live), Some(Shown::On))
        );
        assert_eq!(post.day, Date::from_ymd_opt(2026, 1, 2));
        assert_eq!(post.city, None);
    }
}

#[tokio::test]
async fn an_assigned_time_keeps_its_day_until_it_is_stored() {
    let parts = [("clock(4i)", "16"), ("clock(5i)", "24")];
    let utc = |clock: Option<Attr<ZonedTimeOfDayAttr>>| clock.unwrap().0.utc().to_rfc3339();
    for db in posts("own_ui_clock").await {
        with_zone(
            TimeZone::named("Pacific Time (US & Canada)").unwrap(),
            async {
                let new = Post::new().assign_parts(Post::clock, parts).unwrap();
                assert_eq!(utc(new.attribute(Post::clock)), "2000-01-02T00:24:00+00:00");
                let post = new.create().on(&db).await.unwrap();
                assert_eq!(utc(post.clock.clone()), "2000-01-01T00:24:00+00:00");
                let change = post.change().assign(Post::clock, "16:25").unwrap();
                assert_eq!(
                    utc(change.attribute(Post::clock)),
                    "2000-01-02T00:25:00+00:00"
                );
            },
        )
        .await;
    }
}

#[test]
fn a_value_the_type_refuses_is_an_error() {
    let unknown = Post::new().assign(Post::state, "gone").map(|_| ());
    match unknown {
        Err(Error::UnstorableValue { column, message }) => {
            assert_eq!(column.as_deref(), Some("state"));
            assert_eq!(message, "'gone' is not one of draft, live");
        }
        other => panic!("{other:?}"),
    }
    // `1` is no stored value of the enum, and the text of a stored number is not that number.
    assert!(State::cast_input(1.into()).is_err());
    assert!(State::cast_input("2".into()).is_err());
    let wide = Post::new().assign(Post::views, i64::MAX).map(|_| ());
    assert!(matches!(wide, Err(Error::ValueOutOfRange { column: Some(c), .. }) if c == "views"));
}

#[tokio::test]
async fn an_unknown_label_can_be_a_validation_error() {
    for db in posts("own_ui_unknown").await {
        let new = Post::new().assign_validated(Post::state, "gone").unwrap();
        assert_eq!(new.before_type_cast(Post::state), "gone".into());
        let errors = new.validate().unwrap_err();
        assert_eq!(
            errors.full_messages(),
            ["State is not included in the list"]
        );
        assert!(new
            .clone()
            .create()
            .on(&db)
            .await
            .unwrap_err()
            .to_string()
            .contains("is not included in the list"));
        // A later value takes its place.
        let new = new.set(Post::state, None);
        assert!(new.validate().is_ok());
        let post = new.create().on(&db).await.unwrap();

        let change = post.change().assign_validated(Post::state, "gone").unwrap();
        assert!(change.validate().is_err());
        assert!(change
            .update()
            .on(&db)
            .await
            .unwrap_err()
            .to_string()
            .contains("is not included in the list"));
        let change = post.change().assign_validated(Post::state, "live").unwrap();
        assert_eq!(
            change.update().on(&db).await.unwrap().state,
            Some(State::Live)
        );
    }
}

#[tokio::test]
async fn parts_make_one_value() {
    let form = [
        ("title", "ignored"),
        ("day(1i)", "2004"),
        ("day(2i)", "6"),
        ("day(3i)", "24"),
        ("at(1i)", "2004"),
        ("at(2i)", "6"),
        ("at(3i)", "24"),
        ("at(4i)", "16"),
        ("at(5i)", "24"),
        ("zoned_at(1i)", "2004"),
        ("zoned_at(2i)", "6"),
        ("zoned_at(3i)", "24"),
        ("zoned_at(4i)", "16"),
        ("zoned_at(5i)", "24"),
        ("address(1)", "The Street"),
        ("address(2)", "The City"),
    ];
    for db in posts("own_ui_parts").await {
        let post = with_zone(
            TimeZone::named("Pacific Time (US & Canada)").unwrap(),
            async {
                let new = Post::new()
                    .assign_parts(Post::day, form)
                    .and_then(|p| p.assign_parts(Post::at, form))
                    .and_then(|p| p.assign_parts(Post::zoned_at, form))
                    .and_then(|p| p.assign_composed_parts::<Address, _, _>(form))
                    .unwrap();
                assert!(!new.came_from_user(Post::at));
                new.create().on(&db).await.unwrap()
            },
        )
        .await;
        assert_eq!(post.title, None);
        assert_eq!(post.day.unwrap().to_string(), "2004-06-24");
        assert_eq!(post.at.unwrap().to_string(), "2004-06-24 16:24:00");
        let instant = post.zoned_at.as_ref().unwrap().0.utc();
        assert_eq!(instant.to_rfc3339(), "2004-06-24T23:24:00+00:00");
        assert_eq!(post.street.as_deref(), Some("The Street"));

        let blank = [("day(1i)", ""), ("day(2i)", ""), ("day(3i)", "")];
        let change = post.change().assign_parts(Post::day, blank).unwrap();
        assert_eq!(change.attribute(Post::day), None);
        // Pairs of other attributes change nothing.
        let same = post.change().assign_parts(Post::day, [("at(1i)", "2004")]);
        assert!(!same.unwrap().has_changes_to_save());
        let bad = post.change().assign_parts(Post::at, [("at(4i)", "16")]);
        assert!(matches!(
            bad.map(|_| ()),
            Err(Error::MultiparameterAssignment(_))
        ));
        let change = post
            .change()
            .assign_composed_parts::<Address, _, _>([("address(2)", "Rome"), ("address(1)", "")])
            .unwrap();
        let moved = Address {
            street: None,
            city: Some("Rome".to_owned()),
        };
        assert_eq!(change.composed::<Address>(), Some(moved));
    }
}

#[tokio::test]
async fn setting_a_key_keeps_the_others() {
    let red = || Some("red".to_owned());
    for db in posts("own_ui_keys").await {
        let new = Post::new()
            .set(
                Post::settings,
                Json(Settings {
                    color: None,
                    size: Some(4),
                }),
            )
            .set(Post::COLOR, red());
        assert_eq!(new.attribute_change_key(Post::COLOR), Some((None, red())));
        let post = new.create().on(&db).await.unwrap();
        let change = post.change().set(Post::COLOR, Some("blue".to_owned()));
        assert!(change.will_save_change_to_key(Post::COLOR));
        let post = change.update().on(&db).await.unwrap();
        let stored = post.settings.as_ref().unwrap();
        assert_eq!(
            (stored.0.color.as_deref(), stored.0.size),
            (Some("blue"), Some(4))
        );

        // A document with a codec, here YAML.
        let size: Key<Post, Settings, Option<i64>, _> =
            Key::coded(Post::options, |s: &Settings| s.size).writes(|s, v| s.size = v);
        let post = post.change().set(size, 7).update().on(&db).await.unwrap();
        let post = post.change().set(size, 8);
        assert_eq!(post.attribute_change_key(size), Some((Some(7), Some(8))));
        let post = post.update().on(&db).await.unwrap();
        assert_eq!(post.options.as_ref().unwrap().0.size, Some(8));

        // A NULL document starts from the default one.
        let empty = Post::new().create().on(&db).await.unwrap();
        let change = empty.change().set(Post::COLOR, red());
        assert_eq!(change.attribute(Post::settings).unwrap().0.size, None);

        let mut tracked = Tracked::new(post);
        tracked.set(Post::COLOR, red());
        assert_eq!(tracked.settings.as_ref().unwrap().0.size, Some(4));
        assert_eq!(
            tracked.attribute_change_key(Post::COLOR),
            Some((Some("blue".to_owned()), red()))
        );
    }
}

#[tokio::test]
async fn a_change_in_place_is_saved() {
    for db in posts("own_ui_in_place").await {
        let mut draft = Post::new().unsaved(&db).await.unwrap();
        draft.change_in_place(Post::settings, |_| {});
        assert!(draft.changed().is_empty());
        draft.change_in_place(Post::settings, |s| s.0.size = Some(1));
        draft.set(Post::COLOR, Some("red".to_owned()));
        draft.set(Post::title, "New");
        let post = draft.into_build().create().on(&db).await.unwrap();
        // The column the draft left alone has the table's default.
        assert_eq!((post.title.as_deref(), post.views), (Some("New"), Some(3)));
        let settings = post.settings.clone().unwrap().0;
        assert_eq!(
            (settings.color.as_deref(), settings.size),
            (Some("red"), Some(1))
        );

        let mut tracked = Tracked::new(post);
        assert!(!tracked.change().has_changes_to_save());
        tracked.settings.as_mut().unwrap().0.size = Some(2);
        assert_eq!(
            tracked.attribute_was_key(Post::COLOR),
            Some(Some("red".to_owned()))
        );
        assert!(!tracked.attribute_changed_key(Post::COLOR));
        tracked.will_change(Post::title);
        let saved = tracked.change().update_saved().on(&db).await.unwrap();
        assert!(saved.saved_change_to_attribute(Post::settings));
        assert!(!saved.saved_change_to_attribute(Post::views));
        let found = Post::find(saved.id).on(&db).await.unwrap();
        assert_eq!(found.settings.unwrap().0.size, Some(2));
    }
}

#[test]
fn a_transient_attribute_has_the_type_of_its_field() {
    let types = Post::attribute_types();
    let score = types.iter().find(|(name, _)| *name == "score").unwrap();
    assert_eq!(score.1, loco_orm::types::LogicalType::BigInt);
}
