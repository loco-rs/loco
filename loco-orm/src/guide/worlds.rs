//! Models the querying guide's fragments build on, besides the bookstore's (`scope/bookstore.rs`).
//! Not public API; a doctest imports them with `use loco_orm::guide::bookstore::worlds::*;`.
#![allow(missing_docs)]

use super::Author;
use crate::prelude::*;

/// A value of any type, for the variables a fragment starts from. Never called: the doctests that use it
/// are `no_run`.
#[must_use]
#[allow(clippy::unimplemented, reason = "doc placeholder, never called")]
pub fn any<T>() -> T {
    unimplemented!("a guide fragment's starting value")
}

#[model]
#[has_many(notes: Note, foreign_key = writer_id)]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
}

#[model]
#[belongs_to(writer: Writer)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub body: Option<String>,
    pub archived: bool,
    pub score: i32,
    pub tag: Option<String>,
    pub street: Option<String>,
    pub city: Option<String>,
    pub writer_id: Option<Id<Writer>>,
    pub created_at: Timestamp,
}

#[model]
#[has_many(comments: Comment)]
#[belongs_to(author: Author, foreign_key = author_id)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: Option<String>,
    pub author_id: Option<Id<Author>>,
    pub tags_count: i32,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: Option<String>,
    pub post_id: Option<Id<Post>>,
    pub author_id: Option<Id<Author>>,
}

#[model]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
    pub author_name: Option<String>,
    pub approved: bool,
    pub replies_count: i32,
    pub written_on: Option<NaiveDateTime>,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(captain: Captain)]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: Option<String>,
    pub color: Option<String>,
    pub legs: Option<i32>,
    pub captain_id: Option<Id<Captain>>,
    pub nest_id: Option<i32>,
}

#[model]
#[has_many(birds: Bird, foreign_key = captain_id)]
#[has_one(ship: Ship, foreign_key = captain_id)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

#[model]
#[belongs_to(captain: Captain)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model]
pub struct Event {
    pub id: Id<Event>,
    pub kind: Option<String>,
    pub score: Option<i32>,
    pub seq: Option<i32>,
    pub visit_id: Option<i32>,
    pub stream_id: Option<i32>,
    pub occurred_at: Option<NaiveDateTime>,
    pub starts_at: Option<NaiveDateTime>,
}

#[model]
pub struct Person {
    pub id: Id<Person>,
    pub name: Option<String>,
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub name: Option<String>,
    pub token: Option<String>,
    pub password_digest: Option<String>,
    pub active: bool,
    pub followers_count: i32,
    pub sign_in_count: i32,
    pub created_at: Timestamp,
}

#[model]
pub struct Crew {
    pub id: Id<Crew>,
    pub name: Option<String>,
}

#[model]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub label: Option<String>,
}

#[model]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: Option<String>,
}

#[model]
pub struct Widget {
    pub id: Id<Widget>,
    pub code: Option<String>,
    pub token: Option<String>,
}

#[model]
pub struct Job {
    pub id: Id<Job>,
    pub due: Option<NaiveDateTime>,
    pub started: Option<NaiveDateTime>,
}

#[model]
pub struct Product {
    pub id: Id<Product>,
    pub handle: Option<String>,
    pub price: Option<i32>,
    pub compare_at_price_cents: Option<i32>,
}

#[model]
#[has_many(cars: Car, foreign_key = team_id)]
pub struct Team {
    pub id: Id<Team>,
    pub name: Option<String>,
}

#[model]
#[belongs_to(team: Team)]
#[has_many(bulbs: Bulb, foreign_key = car_id)]
pub struct Car {
    pub id: Id<Car>,
    pub name: Option<String>,
    pub team_id: Option<Id<Team>>,
}

#[model]
#[belongs_to(car: Car)]
pub struct Bulb {
    pub id: Id<Bulb>,
    pub name: Option<String>,
    pub car_id: Option<Id<Car>>,
}

#[model]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

#[model]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
}

/// A fresh in-memory SQLite database, for the guide fragments that run.
#[allow(clippy::expect_used, reason = "in-memory SQLite always opens")]
pub async fn memory_db() -> Db {
    Db::connect("sqlite::memory:")
        .await
        .expect("in-memory SQLite")
}

/// `CREATE TABLE` for model `M`, derived from its `COLUMNS` (SQLite types), so a fragment that declares
/// its own `#[model]` struct can run against a real table.
pub async fn create_table<M: crate::model::Model>(db: &Db) -> Result<()> {
    use crate::types::LogicalType as T;
    let cols: Vec<String> = M::COLUMNS
        .iter()
        .map(|c| {
            let ty = match c.logical {
                T::Bool | T::SmallInt | T::Integer | T::BigInt => "INTEGER",
                T::Real | T::Double => "REAL",
                T::Bytes => "BLOB",
                _ => "TEXT",
            };
            let mut s = format!("{} {ty}", crate::render::quote::ident(c.name));
            if c.primary_key {
                s.push_str(if ty == "INTEGER" {
                    " PRIMARY KEY"
                } else {
                    " NOT NULL PRIMARY KEY"
                });
            } else if c.has_default {
                s.push_str(match ty {
                    "INTEGER" | "REAL" => " NOT NULL DEFAULT 0",
                    _ => " NOT NULL DEFAULT ''",
                });
            } else if !c.nullable {
                s.push_str(" NOT NULL");
            }
            s
        })
        .collect();
    let sql = format!(
        "CREATE TABLE {} ({})",
        crate::render::quote::ident(M::TABLE),
        cols.join(", ")
    );
    crate::raw::execute(&sql).run().on(db).await?;
    Ok(())
}
