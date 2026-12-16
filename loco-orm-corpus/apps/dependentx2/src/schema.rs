//! Migrations and models. Every write statement is recorded by the steps' hook.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAll;

impl Change for CreateAll {
    fn change(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("name").limit(30);
        });
        for table in [
            "posts", "notes", "tags", "locks", "guards", "profiles", "avatars", "badges", "seals",
            "stamps",
        ] {
            s.create_table(table, |t| {
                t.id();
                t.string("name").limit(30);
                t.big_integer("person_id").null();
                t.index("person_id");
            });
        }
        s.create_table("photos", |t| {
            t.id();
            t.string("name").limit(30);
        });
        s.create_table("comments", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("commentable_type").limit(30);
            t.big_integer("commentable_id");
        });
        s.create_table("groups", |t| {
            t.id();
            t.string("name").limit(30);
        });
        s.create_table("memberships", |t| {
            t.id();
            t.big_integer("person_id");
            t.big_integer("group_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_all", CreateAll),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "people")]
#[has_many(posts: Post, foreign_key = person_id, dependent = delete)]
#[has_many(notes: Note, foreign_key = person_id, dependent = delete_all)]
#[has_many(tags: Tag, foreign_key = person_id, dependent = nullify)]
#[has_many(locks: Lock, foreign_key = person_id, dependent = restrict_with_exception)]
#[has_many(guards: Guard, foreign_key = person_id, dependent = restrict_with_error)]
#[has_one(profile: Profile, foreign_key = person_id, dependent = delete)]
#[has_one(avatar: Avatar, foreign_key = person_id, dependent = delete_all)]
#[has_one(badge: Badge, foreign_key = person_id, dependent = nullify)]
#[has_one(seal: Seal, foreign_key = person_id, dependent = restrict_with_exception)]
#[has_one(stamp: Stamp, foreign_key = person_id, dependent = restrict_with_error)]
#[has_many(memberships: Membership, foreign_key = person_id)]
#[has_many(groups: Group, through = memberships, source = group, dependent = delete_all)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

macro_rules! child {
    ($($m:ident => $t:literal),+) => {$(
        #[model(table_name = $t)]
        pub struct $m {
            pub id: Id<$m>,
            pub name: String,
            pub person_id: Option<Id<Person>>,
        }
    )+};
}
child!(Note => "notes", Tag => "tags", Lock => "locks", Guard => "guards", Profile => "profiles", Avatar => "avatars", Badge => "badges", Seal => "seals", Stamp => "stamps");

#[model(table_name = "posts")]
#[has_many(comments: Comment, as = commentable, dependent = delete)]
pub struct Post {
    pub id: Id<Post>,
    pub name: String,
    pub person_id: Option<Id<Person>>,
}

#[model(table_name = "photos")]
#[has_many(comments: Comment, as = commentable, dependent = delete_all)]
pub struct Photo {
    pub id: Id<Photo>,
    pub name: String,
}

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub name: String,
    #[polymorphic(Post, Photo)]
    pub commentable: CommentCommentable,
}

#[model(table_name = "groups")]
pub struct Group {
    pub id: Id<Group>,
    pub name: String,
}

#[model(table_name = "memberships")]
#[belongs_to(person: Person)]
#[belongs_to(group: Group)]
pub struct Membership {
    pub id: Id<Membership>,
    pub person_id: Id<Person>,
    pub group_id: Id<Group>,
}
