//! Migrations and models for the inheritance app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateInheritance;

impl Change for CreateInheritance {
    fn change(&self, s: &mut Schema) {
        s.create_table("folders", |t| {
            t.id();
            t.string("name").limit(64);
        });
        // STI table, discriminator `kind` (Rails: self.inheritance_column = "kind")
        s.create_table("assets", |t| {
            t.id();
            t.string("kind").limit(16).null();
            t.string("name").limit(64);
            t.references("folder_id", "folders").null();
            t.integer("size").default(0);
            t.timestamps();
        });
        // STI under an abstract Rails superclass
        s.create_table("articles", |t| {
            t.id();
            t.string("kind").limit(16).null();
            t.string("title").limit(64);
            t.integer("words").default(0);
        });
        // polymorphic `subject` over Asset (an STI base) and Article
        s.create_table("notes", |t| {
            t.id();
            t.string("subject_type").limit(16);
            t.big_integer("subject_id");
            t.string("body").limit(64);
            t.index(["subject_type", "subject_id"]);
        });
        s.create_table("messages", |t| {
            t.id();
            t.string("subject").limit(64);
        });
        s.create_table("remarks", |t| {
            t.id();
            t.string("body").limit(64);
        });
        // delegated_type :entryable, types: Message, Remark
        s.create_table("entries", |t| {
            t.id();
            t.string("entryable_type").limit(16);
            t.big_integer("entryable_id");
            t.index(["entryable_type", "entryable_id"]);
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_inheritance", CreateInheritance);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[db_enum]
pub enum Kind {
    #[stored("Image")]
    Image,
    #[stored("Video")]
    Video,
    #[stored("Clip")]
    Clip,
    #[stored("Document")]
    Document,
}

#[model(table_name = "folders")]
#[has_many(assets: Asset)]
#[has_many(videos: Video, foreign_key = folder_id)]
pub struct Folder {
    pub id: Id<Folder>,
    pub name: String,
}

#[model(table_name = "assets", sti(column = kind), timestamps)]
#[belongs_to(folder: Folder, optional)]
pub struct Asset {
    pub id: Id<Asset>,
    pub kind: Option<Kind>,
    pub name: String,
    pub folder_id: Option<Id<Folder>>,
    #[column(default)]
    pub size: i32,
}

#[model(table_name = "assets", sti(column = kind, kinds = [Kind::Image], within = [Asset]), timestamps)]
pub struct Image {
    pub id: Id<Image>,
    pub kind: Kind,
    pub name: String,
    pub folder_id: Option<Id<Folder>>,
    #[column(default)]
    pub size: i32,
}

#[model(table_name = "assets", sti(column = kind, kinds = [Kind::Video, Kind::Clip]), timestamps)]
pub struct Video {
    pub id: Id<Video>,
    pub kind: Kind,
    pub name: String,
    pub folder_id: Option<Id<Folder>>,
    #[column(default)]
    pub size: i32,
}

#[model(table_name = "assets", sti(column = kind, kinds = [Kind::Clip]), timestamps)]
pub struct Clip {
    pub id: Id<Clip>,
    pub kind: Kind,
    pub name: String,
    pub folder_id: Option<Id<Folder>>,
    #[column(default)]
    pub size: i32,
}

#[model(table_name = "assets", sti(column = kind, kinds = [Kind::Document], within = [Asset]), timestamps)]
pub struct Document {
    pub id: Id<Document>,
    pub kind: Kind,
    pub name: String,
    pub folder_id: Option<Id<Folder>>,
    #[column(default)]
    pub size: i32,
}

#[sti_enum(base = Asset, kind = Kind, column = kind)]
pub enum AnyAsset {
    #[base]
    Asset(Asset),
    Image(Image),
    Video(Video),
    Clip(Clip),
    Document(Document),
}

// ---- an abstract superclass: Rails `Content < ApplicationRecord` (abstract_class = true) has no
// table; Article is the STI base_class under it. Loco has no abstract model: the shared part is a trait.
#[db_enum]
pub enum Genre {
    #[stored("Review")]
    Review,
    #[stored("Essay")]
    Essay,
}

#[model(table_name = "articles", sti(column = kind))]
pub struct Article {
    pub id: Id<Article>,
    pub kind: Option<Genre>,
    pub title: String,
    #[column(default)]
    pub words: i32,
}

#[model(table_name = "articles", sti(column = kind, kinds = [Genre::Review]))]
pub struct Review {
    pub id: Id<Review>,
    pub kind: Genre,
    pub title: String,
    #[column(default)]
    pub words: i32,
}

#[model(table_name = "articles", sti(column = kind, kinds = [Genre::Essay]))]
pub struct Essay {
    pub id: Id<Essay>,
    pub kind: Genre,
    pub title: String,
    #[column(default)]
    pub words: i32,
}

#[sti_enum(base = Article, kind = Genre, column = kind)]
pub enum AnyArticle {
    #[base]
    Article(Article),
    Review(Review),
    Essay(Essay),
}

/// What `Content` (the abstract class) gives its descendants.
pub trait Content {
    fn headline(&self) -> String;
    fn long_form(&self) -> bool;
}

// ---- polymorphic `subject` over an STI base (Asset) and Article
#[model(table_name = "notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Asset, Article)]
    pub subject: NoteSubject,
    pub body: String,
}

// ---- delegated_type :entryable, types: Message, Remark
#[model(table_name = "messages")]
pub struct Message {
    pub id: Id<Message>,
    pub subject: String,
}

#[model(table_name = "remarks")]
pub struct Remark {
    pub id: Id<Remark>,
    pub body: String,
}

#[model(table_name = "entries")]
#[delegated_type(entryable(Message, Remark))]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Remark)]
    pub entryable: EntryEntryable,
}
