//! loco-orm, written the way its guide says: `find`, `query().order_by().limit().all()`,
//! `Post::new()...create()`, `post.change()...update()`, `with(User::posts)`.

use loco_orm::prelude::*;
use loco_orm::ConnectOptions;

use crate::common::{Target, POSTS_PER_USER, SEEDED_POSTS, USERS};
use crate::timed;

#[model(table = "bench_users")]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    pub email: String,
}

#[model(table = "bench_posts")]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
}

pub struct Bench {
    db: Db,
    post: Post,
    n: u64,
}

impl Bench {
    pub async fn connect(t: &Target) -> Result<Self, String> {
        // ORM_BENCH_ROW_BUFFER=n overrides the SQLite row buffer (D145 step 3).
        let mut options = ConnectOptions::new(t.url.clone());
        if let Some(n) = std::env::var("ORM_BENCH_ROW_BUFFER")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            options = options.row_buffer_size(n);
        }
        let db = Db::connect_with(options).await.map_err(|e| e.to_string())?;
        let post = Post::find(Id::<Post>::new(1), &db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Bench { db, post, n: 0 })
    }

    /// Allocations and bytes per call of rendering two selects (find by key, list), the
    /// first call (a cache miss) apart from the next ones.
    #[cfg(feature = "alloc-count")]
    pub fn render_allocs(&self, backend: crate::common::Backend) -> Vec<(String, (f64, f64))> {
        use loco_orm::error::Dialect;
        let dialect = match backend {
            crate::common::Backend::Sqlite => Dialect::Sqlite,
            crate::common::Backend::Postgres => Dialect::Postgres,
        };
        let mut out = Vec::new();
        let find = |id: i64| {
            Post::query()
                .filter(Post::id.eq(Id::<Post>::new(id)))
                .limit(1)
        };
        let list = |n: u64| Post::query().order_by(Post::id).limit(n);
        // Queries are built outside the counted region; only the render is counted.
        let queries: Vec<_> = (1..=1000).map(find).collect();
        let _ = queries[0].render_counts(dialect);
        let mut i = 1;
        out.push((
            "render find by key (next)".to_owned(),
            crate::alloc::per_call(999, || {
                let _ = queries[i].render_counts(dialect);
                i += 1;
            }),
        ));
        let lists: Vec<_> = (1..=1000).map(list).collect();
        let _ = lists[0].render_counts(dialect);
        let mut i = 1;
        out.push((
            "render list 100 (next)".to_owned(),
            crate::alloc::per_call(999, || {
                let _ = lists[i].render_counts(dialect);
                i += 1;
            }),
        ));
        out
    }

    /// One pass of `iters` calls of operation `op` (0 = b1 .. 4 = b5), microseconds per call.
    pub async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
        let e = |e: loco_orm::Error| e.to_string();
        let db = &self.db;
        let sink = USERS as i64 + 1;
        Ok(match op {
            0 => timed!(iters, |i| {
                let id = (i % SEEDED_POSTS as usize) as i64 + 1;
                let post = Post::find(Id::<Post>::new(id), db).await.map_err(e)?;
                assert_eq!(post.id.get(), &id);
                std::hint::black_box(post)
            }),
            1 => timed!(iters, |_i| {
                let posts = Post::query()
                    .order_by(Post::id)
                    .limit(100)
                    .all(db)
                    .await
                    .map_err(e)?;
                assert_eq!(posts.len(), 100);
                assert_eq!(posts[0].id.get(), &1);
                std::hint::black_box(posts)
            }),
            2 => timed!(iters, |i| {
                let post = Post::new()
                    .user_id(Id::<User>::new(sink))
                    .title(format!("new {i}"))
                    .create(db)
                    .await
                    .map_err(e)?;
                assert!(*post.id.get() > SEEDED_POSTS);
                std::hint::black_box(post)
            }),
            3 => timed!(iters, |_i| {
                self.n += 1;
                let title = format!("t{}", self.n);
                self.post = self
                    .post
                    .clone()
                    .change()
                    .title(title.clone())
                    .update(db)
                    .await
                    .map_err(e)?;
                assert_eq!(self.post.title, title);
            }),
            _ => timed!(iters, |_i| {
                let users = User::query()
                    .with(User::posts)
                    .order_by(User::id)
                    .limit(USERS as u64)
                    .all(db)
                    .await
                    .map_err(e)?;
                assert_eq!(users.len(), USERS);
                assert_eq!(
                    users.iter().map(|u| u.posts().len()).sum::<usize>(),
                    USERS * POSTS_PER_USER
                );
                std::hint::black_box(users)
            }),
        })
    }
}
