//! `after_find` and `after_initialize` run once for each record a statement loads, however many
//! joined rows repeat it (Rails builds a record on the first row that holds it).

use std::sync::Mutex;

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

static FOUND: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn found() -> Vec<String> {
    let mut found = std::mem::take(&mut *FOUND.lock().unwrap());
    found.sort();
    found
}

fn log(name: &str) {
    FOUND.lock().unwrap().push(name.to_owned());
}

#[model(table_name = "fo_authors", callbacks)]
#[has_many(posts: FoPost, foreign_key = author_id)]
#[has_many(notes: FoNote, foreign_key = author_id)]
pub struct FoAuthor {
    pub id: Id<FoAuthor>,
    pub name: String,
}

impl Callbacks for FoAuthor {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find(|author| log(&author.name));
    }
}

#[model(table_name = "fo_posts", callbacks)]
#[belongs_to(author: FoAuthor)]
pub struct FoPost {
    pub id: Id<FoPost>,
    pub author_id: Id<FoAuthor>,
    pub title: String,
}

impl Callbacks for FoPost {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_find(|post| log(&post.title))
            .after_initialize(|post| {
                if let Some(post) = post {
                    log(&format!("{} initialized", post.title));
                }
            });
    }
}

#[model(table_name = "fo_notes")]
#[belongs_to(author: FoAuthor)]
pub struct FoNote {
    pub id: Id<FoNote>,
    pub author_id: Id<FoAuthor>,
}

/// Its key has two columns.
#[model(table_name = "fo_cars", primary_key = (make, name), callbacks)]
#[has_many(reviews: FoReview, foreign_key = (car_make, car_name))]
pub struct FoCar {
    pub make: String,
    pub name: String,
}

impl Callbacks for FoCar {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find(|car| log(&car.name));
    }
}

#[model(table_name = "fo_reviews")]
#[belongs_to(car: FoCar, foreign_key = (car_make, car_name))]
pub struct FoReview {
    pub id: Id<FoReview>,
    pub car_make: String,
    pub car_name: String,
}

#[tokio::test]
async fn a_joined_record_is_found_once() {
    let mut all = vec![sqlite().await];
    all.extend(pg("fo").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigint PRIMARY KEY"
        };
        for statement in [
            "CREATE TABLE fo_authors (id PK, name text NOT NULL)",
            "CREATE TABLE fo_posts (id PK, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE fo_notes (id PK, author_id bigint NOT NULL)",
            "CREATE TABLE fo_cars (make text NOT NULL, name text NOT NULL, PRIMARY KEY (make, name))",
            "CREATE TABLE fo_reviews (id PK, car_make text NOT NULL, car_name text NOT NULL)",
            "INSERT INTO fo_authors VALUES (1, 'ann')",
            "INSERT INTO fo_posts VALUES (1, 1, 'p1'), (2, 1, 'p2')",
            "INSERT INTO fo_notes VALUES (1, 1), (2, 1), (3, 1)",
            "INSERT INTO fo_cars VALUES ('m', 'car')",
            "INSERT INTO fo_reviews VALUES (1, 'm', 'car'), (2, 'm', 'car')",
        ] {
            raw::execute(&statement.replace("PK", pk))
                .run()
                .on(db)
                .await
                .unwrap();
        }
        found();

        // Six joined rows: two posts beside three notes.
        let authors = FoAuthor::query()
            .eager_load(FoAuthor::posts)
            .eager_load(FoAuthor::notes)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(authors[0].posts().len(), 2);
        assert_eq!(authors[0].notes().len(), 3);
        assert_eq!(
            found(),
            ["ann", "p1", "p1 initialized", "p2", "p2 initialized"]
        );

        // Two posts of one author.
        let posts = FoPost::query()
            .eager_load(FoPost::author)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(posts.len(), 2);
        assert!(posts.iter().all(|post| post.author().name == "ann"));
        assert_eq!(
            found(),
            ["ann", "p1", "p1 initialized", "p2", "p2 initialized"]
        );

        // A parent with a key of two columns, on two rows.
        let cars = FoCar::query()
            .eager_load(FoCar::reviews)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!((cars.len(), cars[0].reviews().len()), (1, 2));
        assert_eq!(found(), ["car"]);
    }
}
