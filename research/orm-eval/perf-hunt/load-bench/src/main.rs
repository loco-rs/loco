//! Eager-load micro-bench (PERF-HUNT item 3). SQLite in memory or PG (`LB_PG_URL`).
//!   LB_ONLY=<name>  LB_ITERS=<n>  LB_AUTHORS=<n> (default 100; 10 posts each, 5 comments per post, 3 tags per post)
use std::time::Instant;

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "lb_authors")]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(tags: Tag, through = posts, source = tags)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "lb_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table = "lb_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

#[model(table = "lb_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table = "lb_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

const DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS lb_taggings",
    "DROP TABLE IF EXISTS lb_comments",
    "DROP TABLE IF EXISTS lb_tags",
    "DROP TABLE IF EXISTS lb_posts",
    "DROP TABLE IF EXISTS lb_authors",
    "CREATE TABLE lb_authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE lb_posts (id INTEGER PRIMARY KEY, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE lb_comments (id INTEGER PRIMARY KEY, post_id INTEGER NOT NULL, body TEXT NOT NULL)",
    "CREATE TABLE lb_tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE lb_taggings (id INTEGER PRIMARY KEY, post_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE INDEX lb_posts_author ON lb_posts (author_id)",
    "CREATE INDEX lb_comments_post ON lb_comments (post_id)",
    "CREATE INDEX lb_taggings_post ON lb_taggings (post_id)",
    "CREATE INDEX lb_taggings_tag ON lb_taggings (tag_id)",
];

fn env(k: &str, d: u64) -> u64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

#[tokio::main]
async fn main() -> Result<()> {
    let url = std::env::var("LB_PG_URL").unwrap_or_else(|_| "sqlite::memory:".into());
    let pg = url.starts_with("postgres");
    let db = Db::connect(&url).await?;
    for s in DDL {
        raw::execute(s).run(&db).await?;
    }
    let n = env("LB_AUTHORS", 100) as i64;
    // Bulk seed with plain SQL: this is not what is measured.
    let mut tag_values = Vec::new();
    for t in 1..=20 {
        tag_values.push(format!("({t},'tag{t}')"));
    }
    raw::execute(&format!("INSERT INTO lb_tags (id,name) VALUES {}", tag_values.join(","))).run(&db).await?;
    let (mut pid, mut cid, mut gid) = (0, 0, 0);
    let mut a = Vec::new();
    let mut p = Vec::new();
    let mut c = Vec::new();
    let mut g = Vec::new();
    for ai in 1..=n {
        a.push(format!("({ai},'author{ai}')"));
        for _ in 0..10 {
            pid += 1;
            p.push(format!("({pid},{ai},'post{pid}')"));
            for _ in 0..5 {
                cid += 1;
                c.push(format!("({cid},{pid},'c{cid}')"));
            }
            for k in 0..3 {
                gid += 1;
                g.push(format!("({gid},{pid},{})", (pid + k) % 20 + 1));
            }
        }
    }
    for (table, cols, rows) in [
        ("lb_authors", "id,name", &a),
        ("lb_posts", "id,author_id,title", &p),
        ("lb_comments", "id,post_id,body", &c),
        ("lb_taggings", "id,post_id,tag_id", &g),
    ] {
        for chunk in rows.chunks(500) {
            raw::execute(&format!("INSERT INTO {table} ({cols}) VALUES {}", chunk.join(","))).run(&db).await?;
        }
    }
    if pg {
        for t in ["lb_authors", "lb_posts", "lb_comments", "lb_tags", "lb_taggings"] {
            raw::execute(&format!("ANALYZE {t}")).run(&db).await?;
        }
    }
    let iters = env("LB_ITERS", 200);
    let only = std::env::var("LB_ONLY").ok();
    let want = |name: &str| only.as_deref().is_none_or(|o| o == name);
    macro_rules! scenario {
        ($name:expr, $body:expr) => {
            if want($name) {
                let mut best = f64::MAX;
                for _ in 0..3 {
                    let t = Instant::now();
                    for _ in 0..iters {
                        let n: usize = $body;
                        std::hint::black_box(n);
                    }
                    best = best.min(t.elapsed().as_secs_f64() * 1e6 / iters as f64);
                }
                println!("{:<14} {:>10.1} us/op   ({})", $name, best, if pg { "pg" } else { "sqlite" });
            }
        };
    }
    scenario!("has_many", Author::query().with(Author::posts).all(&db).await?.len());
    scenario!("belongs_to", Post::query().with(Post::author).limit(500).all(&db).await?.len());
    scenario!("nested", Author::query().with(Author::posts.with(Post::comments)).all(&db).await?.len());
    scenario!("through", Author::query().with(Author::tags).all(&db).await?.len());
    scenario!("through2", Post::query().with(Post::tags).limit(500).all(&db).await?.len());
    scenario!(
        "wide",
        Author::query()
            .with(Author::posts.with(Post::comments).with(Post::tags))
            .all(&db)
            .await?
            .len()
    );
    Ok(())
}
