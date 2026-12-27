//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePosts;

impl Change for CreatePosts {
    fn change(&self, s: &mut Schema) {
        s.create_enum("mood_type", ["happy", "sad", "calm"]);
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(30);
            t.integer("state").null();
            t.string("kind").limit(10).null();
            t.integer("level").null();
            t.integer("tier").null();
            t.integer("stage").null();
            t.integer("grade").null();
            t.integer("visibility").null();
            t.integer("review").null();
            t.enum_native("mood", "mood_type").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_posts", CreatePosts),
    )
    .up()
    .await
    .expect("migrate");
}

/// `enum :state, { draft: 0, published: 1, archived: 2 }`
#[db_enum(int)]
pub enum State {
    Draft = 0,
    Published = 1,
    Archived = 2,
}

impl State {
    pub fn label(&self) -> &'static str {
        match self {
            State::Draft => "draft",
            State::Published => "published",
            State::Archived => "archived",
        }
    }
}

/// `enum :kind, { article: "article", note: "note", memo: "memo" }`
#[db_enum]
pub enum Kind {
    Article,
    Note,
    Memo,
}

#[db_enum(int)]
pub enum Level {
    Low = 0,
    High = 1,
}

#[db_enum(int)]
pub enum Tier {
    Free = 0,
    Paid = 1,
}

#[db_enum(int)]
pub enum Stage {
    Early = 0,
    Late = 1,
}

#[db_enum(int)]
pub enum Grade {
    Gold = 0,
    Silver = 1,
}

#[db_enum(int)]
pub enum Visibility {
    Pub = 0,
    Priv = 1,
}

#[db_enum(int)]
pub enum Review {
    Pending = 0,
    Ok = 1,
    Bad = 2,
}

#[db_enum(native = "mood_type")]
pub enum Mood {
    Happy,
    Sad,
    Calm,
}

fn draft() -> State {
    State::Draft
}

fn pending() -> Review {
    Review::Pending
}

#[model(callbacks)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    #[column(initial = draft)]
    pub state: Option<State>,
    pub kind: Option<Kind>,
    pub level: Option<Level>,
    pub tier: Option<Tier>,
    pub stage: Option<Stage>,
    pub grade: Option<Grade>,
    pub visibility: Option<Visibility>,
    #[column(initial = pending)]
    pub review: Option<Review>,
    pub mood: Option<Mood>,
}

/// Rails `inspect` of an optional label.
pub fn inspect(v: Option<State>) -> String {
    v.map_or_else(|| "nil".to_owned(), |s| format!("{:?}", s.label()))
}

pub static HISTORY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub fn log(event: String) {
    HISTORY.lock().expect("history").push(event);
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_save(|d| {
                let state = d.current(Post::state);
                let was = d.record().and_then(|r| r.state);
                let mood_was = d.record().and_then(|r| r.mood);
                log(format!(
                    "bs:{}:{}:{}",
                    inspect(state),
                    state != was,
                    d.current(Post::mood) != mood_was
                ));
                Ok(())
            })
            .after_save_changes(|_, saved| {
                log(format!(
                    "as:{}",
                    saved.change(Post::state).map_or_else(
                        || "nil".to_owned(),
                        |(a, b)| format!(
                            "[{}, {}]",
                            a.map_or("nil".to_owned(), |s| format!("{:?}", s.label())),
                            b.map_or("nil".to_owned(), |s| format!("{:?}", s.label()))
                        )
                    )
                ));
                Ok(())
            });
    }
}
