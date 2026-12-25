//! Sea-ORM (the version in the Loco workspace): `find_by_id`, `order_by_asc().limit()`,
//! `ActiveModel::insert`, `ActiveModel::update`, and `load_many` for the eager load.

use sea_orm::entity::prelude::*;
use sea_orm::{
    ActiveValue::Set, Database, DatabaseConnection, IntoActiveModel, LoaderTrait, QueryOrder,
    QuerySelect,
};

use std::sync::Arc;

use crate::common::{Target, POSTS_PER_USER, SEEDED_POSTS, USERS};
use crate::extra::Work;
use crate::timed;

mod user {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "bench_users")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub email: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(has_many = "super::post::Entity")]
        Posts,
    }

    impl Related<super::post::Entity> for Entity {
        fn to() -> RelationDef {
            Relation::Posts.def()
        }
    }

    impl ActiveModelBehavior for ActiveModel {}
}

mod post {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "bench_posts")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub user_id: i64,
        pub title: String,
        pub body: Option<String>,
        pub votes: i32,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(
            belongs_to = "super::user::Entity",
            from = "Column::UserId",
            to = "super::user::Column::Id"
        )]
        User,
    }

    impl Related<super::user::Entity> for Entity {
        fn to() -> RelationDef {
            Relation::User.def()
        }
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub struct Bench {
    db: DatabaseConnection,
    post: post::Model,
    n: u64,
}

/// A pool with the settings of the other contenders, of at most `max` connections.
pub(crate) async fn connect(t: &Target, max: Option<u32>) -> Result<DatabaseConnection, String> {
    // Same connection settings as the loco-orm and raw sqlx contenders (raw_sqlx.rs D226): without
    // them SeaORM runs sqlx's defaults, synchronous=FULL (an fsync per commit) and a ping per acquire.
    // ORM_BENCH_SQLX_DEFAULTS=1 keeps sqlx's own defaults.
    let mut opts = sea_orm::ConnectOptions::new(t.url.clone());
    if std::env::var_os("ORM_BENCH_SQLX_DEFAULTS").is_none() {
        // No ping per acquire, on both backends (raw_sqlx.rs: test_before_acquire(false)).
        opts.test_before_acquire(false);
        if !t.url.starts_with("postgres") {
            opts.map_sqlx_sqlite_opts(|o| {
                o.foreign_keys(true)
                    .row_buffer_size(50)
                    .pragma("case_sensitive_like", "ON")
                    .pragma("journal_mode", "WAL")
                    .pragma("synchronous", "NORMAL")
                    .pragma("mmap_size", "134217728")
                    .pragma("journal_size_limit", "67108864")
                    .pragma("cache_size", "2000")
            });
        }
    }
    if let Some(max) = max {
        opts.max_connections(max);
    }
    Database::connect(opts).await.map_err(|e| e.to_string())
}

/// The concurrent operations of `extra.rs`, as Sea-ORM writes them.
pub(crate) fn work(db: &DatabaseConnection, op: usize) -> Work {
    let db = db.clone();
    let sink = USERS as i64 + 1;
    Arc::new(move |task, i| {
        let db = db.clone();
        Box::pin(async move {
            let e = |e: DbErr| e.to_string();
            let find = |id| post::Entity::find_by_id(id).one(&db);
            match op {
                0 => {
                    let id = ((task * 31 + i) % SEEDED_POSTS as usize) as i64 + 1;
                    let post = find(id).await.map_err(e)?.ok_or("row missing")?;
                    std::hint::black_box(post);
                }
                1 => {
                    let posts = post::Entity::find()
                        .order_by_asc(post::Column::Id)
                        .limit(100)
                        .all(&db)
                        .await
                        .map_err(e)?;
                    std::hint::black_box(posts);
                }
                2 => {
                    let new = post::ActiveModel {
                        user_id: Set(sink),
                        title: Set(format!("c{task}-{i}")),
                        ..Default::default()
                    };
                    std::hint::black_box(new.insert(&db).await.map_err(e)?);
                }
                _ => {
                    let post = find(task as i64 + 1)
                        .await
                        .map_err(e)?
                        .ok_or("row missing")?;
                    let mut post = post.into_active_model();
                    post.title = Set(format!("u{task}-{i}"));
                    std::hint::black_box(post.update(&db).await.map_err(e)?);
                }
            }
            Ok(())
        })
    })
}

impl Bench {
    pub async fn connect(t: &Target) -> Result<Self, String> {
        let db = connect(t, None).await?;
        let post = post::Entity::find_by_id(1)
            .one(&db)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("row 1 missing")?;
        Ok(Bench { db, post, n: 0 })
    }

    pub async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
        let e = |e: DbErr| e.to_string();
        let db = &self.db;
        let sink = USERS as i64 + 1;
        Ok(match op {
            0 => timed!(iters, |i| {
                let id = (i % SEEDED_POSTS as usize) as i64 + 1;
                let post = post::Entity::find_by_id(id)
                    .one(db)
                    .await
                    .map_err(e)?
                    .ok_or("b1: row missing")?;
                assert_eq!(post.id, id);
                std::hint::black_box(post)
            }),
            1 => timed!(iters, |_i| {
                let posts = post::Entity::find()
                    .order_by_asc(post::Column::Id)
                    .limit(100)
                    .all(db)
                    .await
                    .map_err(e)?;
                // reason: the seeded list is 100 rows; a pass that read fewer would time the wrong work.
                assert_eq!(posts.len(), 100);
                assert_eq!(posts[0].id, 1);
                std::hint::black_box(posts)
            }),
            2 => timed!(iters, |i| {
                let new = post::ActiveModel {
                    user_id: Set(sink),
                    title: Set(format!("new {i}")),
                    ..Default::default()
                };
                let post = new.insert(db).await.map_err(e)?;
                assert!(post.id > SEEDED_POSTS);
                std::hint::black_box(post)
            }),
            3 => timed!(iters, |_i| {
                self.n += 1;
                let title = format!("t{}", self.n);
                let mut am = self.post.clone().into_active_model();
                am.title = Set(title.clone());
                self.post = am.update(db).await.map_err(e)?;
                assert_eq!(self.post.title, title);
            }),
            _ => timed!(iters, |_i| {
                let users = user::Entity::find()
                    .order_by_asc(user::Column::Id)
                    .limit(USERS as u64)
                    .all(db)
                    .await
                    .map_err(e)?;
                let posts = users.load_many(post::Entity, db).await.map_err(e)?;
                assert_eq!(users.len(), USERS);
                assert_eq!(
                    posts.iter().map(Vec::len).sum::<usize>(),
                    USERS * POSTS_PER_USER
                );
                std::hint::black_box((users, posts))
            }),
        })
    }
}
