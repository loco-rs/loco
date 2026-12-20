//! Association options of unit A1 (D95): `through` (+ `source`, `source_type`), polymorphic
//! `as`, `dependent`, `counter_cache`, nested joins, grouping over a joined column and
//! `Select::exists`. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite
//! always and Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::alias;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::Dialect;

#[model(table_name = "a1_authors")]
#[has_many(posts: Post, dependent = delete)]
#[has_many(written: Comment, foreign_key = author_id)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(tags: Tag, through = posts, source = tags)]
#[has_many(commented_photos: Photo, through = written, source = commentable, source_type = Photo)]
#[has_many(commented_posts: Post, through = written, source = commentable, source_type = Post)]
#[has_one(profile: Profile, dependent = nullify)]
#[has_one(badge: Badge, through = profile)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    #[column(default)]
    pub posts_count: i64,
}

#[model(table_name = "a1_posts")]
#[belongs_to(author: Author, counter_cache = posts_count)]
#[has_many(comments: Comment, as = commentable, dependent = delete_all)]
#[has_many(taggings: Tagging, dependent = delete_all)]
#[has_many(tags: Tag, through = taggings)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "a1_photos")]
#[has_many(comments: Comment, as = commentable, dependent = delete)]
pub struct Photo {
    pub id: Id<Photo>,
    pub url: String,
}

#[model(table_name = "a1_comments")]
#[belongs_to(author: Author)]
pub struct Comment {
    pub id: Id<Comment>,
    pub author_id: Id<Author>,
    pub body: String,
    #[polymorphic(Post, Photo)]
    pub commentable: Commentable,
}

#[model(table_name = "a1_tags")]
#[has_many(taggings: Tagging, dependent = restrict)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "a1_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "a1_profiles")]
#[belongs_to(author: Author)]
#[has_one(badge: Badge)]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Option<Id<Author>>,
    pub bio: String,
}

#[model(table_name = "a1_badges")]
#[belongs_to(profile: Profile)]
pub struct Badge {
    pub id: Id<Badge>,
    pub profile_id: Id<Profile>,
    pub label: String,
}

#[model(table_name = "a1_employees")]
#[belongs_to(manager: Employee, foreign_key = manager_id)]
#[has_many(reports: Employee, foreign_key = manager_id)]
pub struct Employee {
    pub id: Id<Employee>,
    pub manager_id: Option<Id<Employee>>,
    pub name: String,
}

alias!(pub Manager = Employee as "managers");
alias!(pub Boss = Employee as "bosses");

const TABLES: [&str; 9] = [
    "a1_employees",
    "a1_badges",
    "a1_profiles",
    "a1_taggings",
    "a1_tags",
    "a1_comments",
    "a1_photos",
    "a1_posts",
    "a1_authors",
];

fn ddl(dialect: Dialect) -> Vec<String> {
    let (pk, int, text) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "bigint", "text"),
    };
    let mut out: Vec<String> = TABLES
        .iter()
        .map(|table| format!("DROP TABLE IF EXISTS {table}"))
        .collect();
    out.extend([
        format!("CREATE TABLE a1_authors (id {pk}, name {text} NOT NULL, posts_count {int} NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE a1_posts (id {pk}, author_id {int} NOT NULL REFERENCES a1_authors(id), title {text} NOT NULL)"),
        format!("CREATE TABLE a1_photos (id {pk}, url {text} NOT NULL)"),
        format!("CREATE TABLE a1_comments (id {pk}, author_id {int} NOT NULL REFERENCES a1_authors(id), body {text} NOT NULL, commentable_type {text} NOT NULL, commentable_id {int} NOT NULL)"),
        format!("CREATE TABLE a1_tags (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE a1_taggings (id {pk}, post_id {int} NOT NULL REFERENCES a1_posts(id), tag_id {int} NOT NULL REFERENCES a1_tags(id))"),
        format!("CREATE TABLE a1_profiles (id {pk}, author_id {int} REFERENCES a1_authors(id), bio {text} NOT NULL)"),
        format!("CREATE TABLE a1_badges (id {pk}, profile_id {int} NOT NULL REFERENCES a1_profiles(id), label {text} NOT NULL)"),
        format!("CREATE TABLE a1_employees (id {pk}, manager_id {int} REFERENCES a1_employees(id), name {text} NOT NULL)"),
    ]);
    out
}

/// docs/guide/querying.md §40, with its hidden models.
mod guide40 {
    use loco_orm::prelude::*;
    use loco_orm::raw;
    use loco_orm::sql::*;

    #[model(table_name = "g40_shops")]
    #[has_many(items: Item, dependent = delete_all)]
    #[has_many(sales: Sale, through = items, source = sales)]
    pub struct Shop {
        pub id: Id<Shop>,
        pub name: String,
    }
    #[model(table_name = "g40_items")]
    #[belongs_to(shop: Shop)]
    #[has_many(sales: Sale)]
    pub struct Item {
        pub id: Id<Item>,
        pub shop_id: Id<Shop>,
        pub name: String,
    }
    #[model(table_name = "g40_sales")]
    #[belongs_to(item: Item)]
    pub struct Sale {
        pub id: Id<Sale>,
        pub item_id: Id<Item>,
        pub amount: i64,
    }

    pub async fn guide_through(db: &Db) -> Result<()> {
        // Every sale of a shop, without naming the items.
        let sales_of_north = Shop::query()
            .joins(Shop::sales)
            .filter(Shop::name.eq("North"))
            .order(Sale::id)
            .select(Sale::amount)
            .all()
            .on(db)
            .await?;
        // The same chain written link by link, and grouped by a joined column.
        let per_item: Vec<(String, i64)> = Shop::query()
            .joins(Shop::items)
            .joins(Item::sales)
            .group(Item::name)
            .select((Item::name, count()))
            .order(Item::name)
            .all()
            .on(db)
            .await?;
        // Is any item sold more than twice?
        let busy = Item::query()
            .joins(Item::sales)
            .group(Item::name)
            .having(count().gt(2))
            .select((Item::name, count()))
            .exists()
            .on(db)
            .await?;
        assert_eq!(sales_of_north, [5, 7, 1]);
        assert_eq!(per_item, [("mug".to_owned(), 2), ("tea".to_owned(), 1)]);
        assert!(!busy);
        Ok(())
    }

    pub async fn run(db: &Db, serial: &str, int: &str, text: &str) -> Result<()> {
        for ddl in [
            format!("CREATE TABLE g40_shops (id {serial}, name {text} NOT NULL)"),
            format!("CREATE TABLE g40_items (id {serial}, shop_id {int} NOT NULL, name {text} NOT NULL)"),
            format!("CREATE TABLE g40_sales (id {serial}, item_id {int} NOT NULL, amount {int} NOT NULL)"),
        ] {
            raw::execute(&ddl).run().on(db).await?;
        }
        let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
        let mug = Item::new()
            .set(Item::shop_id, north.id)
            .set(Item::name, "mug")
            .create()
            .on(db)
            .await?;
        let tea = Item::new()
            .set(Item::shop_id, north.id)
            .set(Item::name, "tea")
            .create()
            .on(db)
            .await?;
        for (item, amount) in [(mug.id, 5), (mug.id, 7), (tea.id, 1)] {
            Sale::new()
                .set(Sale::item_id, item)
                .set(Sale::amount, amount)
                .create()
                .on(db)
                .await?;
        }
        guide_through(db).await?;
        for table in ["g40_sales", "g40_items", "g40_shops"] {
            raw::execute(&format!("DROP TABLE {table}"))
                .run()
                .on(db)
                .await?;
        }
        Ok(())
    }
}

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn snapshots() {
    let cases: Vec<(&str, Box<dyn Fn(Dialect) -> Result<String>>, &str, &str)> = vec![
        (
            "through join",
            Box::new(|d| {
                Author::query()
                    .joins(Author::comments)
                    .select(Author::name)
                    .to_sql(d)
            }),
            r#"SELECT "a1_authors"."name" FROM "a1_authors" INNER JOIN "a1_posts" ON "a1_posts"."author_id" = "a1_authors"."id" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."commentable_id" = "a1_posts"."id""#,
            r#"SELECT "a1_authors"."name" FROM "a1_authors" INNER JOIN "a1_posts" ON "a1_posts"."author_id" = "a1_authors"."id" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."commentable_id" = "a1_posts"."id""#,
        ),
        (
            "nested join",
            Box::new(|d| {
                Author::query()
                    .joins(Author::posts)
                    .joins(Post::comments)
                    .select(Author::name)
                    .to_sql(d)
            }),
            r#"SELECT "a1_authors"."name" FROM "a1_authors" INNER JOIN "a1_posts" ON "a1_posts"."author_id" = "a1_authors"."id" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."commentable_id" = "a1_posts"."id""#,
            r#"SELECT "a1_authors"."name" FROM "a1_authors" INNER JOIN "a1_posts" ON "a1_posts"."author_id" = "a1_authors"."id" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."commentable_id" = "a1_posts"."id""#,
        ),
        (
            "has_one through left join",
            Box::new(|d| {
                Author::query()
                    .left_joins(Author::badge)
                    .select(Author::name)
                    .to_sql(d)
            }),
            r#"SELECT "a1_authors"."name" FROM "a1_authors" LEFT OUTER JOIN "a1_profiles" ON "a1_profiles"."author_id" = "a1_authors"."id" LEFT OUTER JOIN "a1_badges" ON "a1_badges"."profile_id" = "a1_profiles"."id""#,
            r#"SELECT "a1_authors"."name" FROM "a1_authors" LEFT OUTER JOIN "a1_profiles" ON "a1_profiles"."author_id" = "a1_authors"."id" LEFT OUTER JOIN "a1_badges" ON "a1_badges"."profile_id" = "a1_profiles"."id""#,
        ),
        (
            "source_type join",
            Box::new(|d| {
                Author::query()
                    .joins(Author::commented_photos)
                    .select(Photo::url)
                    .to_sql(d)
            }),
            r#"SELECT "a1_photos"."url" FROM "a1_authors" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."author_id" = "a1_authors"."id" INNER JOIN "a1_photos" ON "a1_photos"."id" = "a1_comments"."commentable_id""#,
            r#"SELECT "a1_photos"."url" FROM "a1_authors" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."author_id" = "a1_authors"."id" INNER JOIN "a1_photos" ON "a1_photos"."id" = "a1_comments"."commentable_id""#,
        ),
        (
            "as join",
            Box::new(|d| {
                Photo::query()
                    .joins(Photo::comments)
                    .select(Photo::url)
                    .to_sql(d)
            }),
            r#"SELECT "a1_photos"."url" FROM "a1_photos" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."commentable_id" = "a1_photos"."id""#,
            r#"SELECT "a1_photos"."url" FROM "a1_photos" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."commentable_id" = "a1_photos"."id""#,
        ),
        (
            "through any",
            Box::new(|d| Author::filter(Author::tags.any(Tag::name.eq("rust"))).to_sql(d)),
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" WHERE EXISTS(SELECT 1 FROM "a1_tags" INNER JOIN "a1_taggings" ON "a1_tags"."id" = "a1_taggings"."tag_id" INNER JOIN "a1_posts" ON "a1_taggings"."post_id" = "a1_posts"."id" WHERE "a1_posts"."author_id" = "a1_authors"."id" AND "a1_tags"."name" = ?)"#,
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" WHERE EXISTS(SELECT 1 FROM "a1_tags" INNER JOIN "a1_taggings" ON "a1_tags"."id" = "a1_taggings"."tag_id" INNER JOIN "a1_posts" ON "a1_taggings"."post_id" = "a1_posts"."id" WHERE "a1_posts"."author_id" = "a1_authors"."id" AND "a1_tags"."name" = $1)"#,
        ),
        (
            "as missing",
            Box::new(|d| Post::filter(Post::comments.missing()).to_sql(d)),
            r#"SELECT "a1_posts"."id", "a1_posts"."author_id", "a1_posts"."title" FROM "a1_posts" LEFT OUTER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."commentable_id" = "a1_posts"."id" WHERE "a1_comments"."commentable_id" IS NULL"#,
            r#"SELECT "a1_posts"."id", "a1_posts"."author_id", "a1_posts"."title" FROM "a1_posts" LEFT OUTER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."commentable_id" = "a1_posts"."id" WHERE "a1_comments"."commentable_id" IS NULL"#,
        ),
        (
            "related count",
            Box::new(|d| {
                Author::filter(Author::posts_count.ne(Author::posts.related_count())).to_sql(d)
            }),
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" WHERE "a1_authors"."posts_count" <> (SELECT COUNT(*) FROM "a1_posts" WHERE "a1_posts"."author_id" = "a1_authors"."id")"#,
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" WHERE "a1_authors"."posts_count" <> (SELECT COUNT(*) FROM "a1_posts" WHERE "a1_posts"."author_id" = "a1_authors"."id")"#,
        ),
        (
            "limit per",
            Box::new(|d| {
                Comment::filter(Comment::body.ne("x"))
                    .limit_per(Comment::author_id, Comment::id.desc(), 2)
                    .to_sql(d)
            }),
            r#"SELECT "a1_comments"."id", "a1_comments"."author_id", "a1_comments"."body", "a1_comments"."commentable_type", "a1_comments"."commentable_id" FROM (SELECT "a1_comments"."id", "a1_comments"."author_id", "a1_comments"."body", "a1_comments"."commentable_type", "a1_comments"."commentable_id", ROW_NUMBER() OVER (PARTITION BY "a1_comments"."author_id" ORDER BY "a1_comments"."id" DESC) AS "__rn" FROM "a1_comments" WHERE "a1_comments"."body" <> ?) AS "a1_comments" WHERE "__rn" <= ? ORDER BY "a1_comments"."author_id" ASC, "a1_comments"."id" DESC"#,
            r#"SELECT "a1_comments"."id", "a1_comments"."author_id", "a1_comments"."body", "a1_comments"."commentable_type", "a1_comments"."commentable_id" FROM (SELECT "a1_comments"."id", "a1_comments"."author_id", "a1_comments"."body", "a1_comments"."commentable_type", "a1_comments"."commentable_id", ROW_NUMBER() OVER (PARTITION BY "a1_comments"."author_id" ORDER BY "a1_comments"."id" DESC) AS "__rn" FROM "a1_comments" WHERE "a1_comments"."body" <> $1) AS "a1_comments" WHERE "__rn" <= $2 ORDER BY "a1_comments"."author_id" ASC, "a1_comments"."id" DESC"#,
        ),
        (
            "source_type exists",
            Box::new(|d| Author::filter(Author::commented_photos.exists()).to_sql(d)),
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = ? AND "a1_comments"."author_id" = "a1_authors"."id" INNER JOIN "a1_photos" ON "a1_photos"."id" = "a1_comments"."commentable_id" WHERE "a1_photos"."id" IS NOT NULL"#,
            r#"SELECT "a1_authors"."id", "a1_authors"."name", "a1_authors"."posts_count" FROM "a1_authors" INNER JOIN "a1_comments" ON "a1_comments"."commentable_type" = $1 AND "a1_comments"."author_id" = "a1_authors"."id" INNER JOIN "a1_photos" ON "a1_photos"."id" = "a1_comments"."commentable_id" WHERE "a1_photos"."id" IS NOT NULL"#,
        ),
        (
            "group by a joined column",
            Box::new(|d| {
                Post::query()
                    .joins(Post::author)
                    .group(Author::name)
                    .select((Author::name, count()))
                    .to_sql(d)
            }),
            r#"SELECT "a1_authors"."name", COUNT(*) FROM "a1_posts" INNER JOIN "a1_authors" ON "a1_authors"."id" = "a1_posts"."author_id" GROUP BY "a1_authors"."name""#,
            r#"SELECT "a1_authors"."name", COUNT(*) FROM "a1_posts" INNER JOIN "a1_authors" ON "a1_authors"."id" = "a1_posts"."author_id" GROUP BY "a1_authors"."name""#,
        ),
        (
            "aliased self join",
            Box::new(|d| {
                Employee::query()
                    .join_alias::<Manager, _, _>(Employee::manager)
                    .select((Employee::name, Manager::col(Employee::name)))
                    .to_sql(d)
            }),
            r#"SELECT "a1_employees"."name", "managers"."name" FROM "a1_employees" INNER JOIN "a1_employees" AS "managers" ON "managers"."id" = "a1_employees"."manager_id""#,
            r#"SELECT "a1_employees"."name", "managers"."name" FROM "a1_employees" INNER JOIN "a1_employees" AS "managers" ON "managers"."id" = "a1_employees"."manager_id""#,
        ),
        (
            "aliased left join, two levels",
            Box::new(|d| {
                Employee::query()
                    .left_join_alias::<Manager, _, _>(Employee::manager)
                    .left_join_alias_from::<Manager, Boss, _, _>(Employee::manager)
                    .select((Employee::name, Boss::col(Employee::name)))
                    .to_sql(d)
            }),
            r#"SELECT "a1_employees"."name", "bosses"."name" FROM "a1_employees" LEFT OUTER JOIN "a1_employees" AS "managers" ON "managers"."id" = "a1_employees"."manager_id" LEFT OUTER JOIN "a1_employees" AS "bosses" ON "bosses"."id" = "managers"."manager_id""#,
            r#"SELECT "a1_employees"."name", "bosses"."name" FROM "a1_employees" LEFT OUTER JOIN "a1_employees" AS "managers" ON "managers"."id" = "a1_employees"."manager_id" LEFT OUTER JOIN "a1_employees" AS "bosses" ON "bosses"."id" = "managers"."manager_id""#,
        ),
    ];
    for (name, build, sqlite, postgres) in cases {
        snap(name, build, sqlite, postgres);
    }
}

/// ann: posts P1 (rust, orm), P2 (rust), P3 (orm); bob: no posts.
/// Comments: c1 (bob) and c2 (ann) on P1, c3 (bob) on P2, c4 (ann) on the photo.
#[allow(dead_code)]
struct Seed {
    ann: Author,
    bob: Author,
    p1: Post,
    p3: Post,
    rust: Tag,
    photo: Photo,
}

async fn seed(db: &Db, dialect: Dialect) -> Result<Seed> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "ann")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "bob")
        .create()
        .on(db)
        .await?;
    let p1 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "P1")
        .create()
        .on(db)
        .await?;
    let p2 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "P2")
        .create()
        .on(db)
        .await?;
    let p3 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "P3")
        .create()
        .on(db)
        .await?;
    let rust = Tag::new().set(Tag::name, "rust").create().on(db).await?;
    let orm = Tag::new().set(Tag::name, "orm").create().on(db).await?;
    for (post, tag) in [(&p1, &rust), (&p1, &orm), (&p2, &rust), (&p3, &orm)] {
        Tagging::new()
            .set(Tagging::post_id, post.id)
            .set(Tagging::tag_id, tag.id)
            .create()
            .on(db)
            .await?;
    }
    let photo = Photo::new()
        .set(Photo::url, "/1.jpg")
        .create()
        .on(db)
        .await?;
    for (author, body, on) in [
        (bob.id, "c1", Commentable::from(p1.id)),
        (ann.id, "c2", Commentable::from(p1.id)),
        (bob.id, "c3", Commentable::from(p2.id)),
        (ann.id, "c4", Commentable::from(photo.id)),
    ] {
        Comment::new()
            .set(Comment::author_id, author)
            .set(Comment::body, body)
            .set(Comment::commentable, on)
            .create()
            .on(db)
            .await?;
    }
    let profile = Profile::new()
        .set(Profile::author_id, Some(ann.id))
        .set(Profile::bio, "hi")
        .create()
        .on(db)
        .await?;
    Badge::new()
        .set(Badge::profile_id, profile.id)
        .set(Badge::label, "gold")
        .create()
        .on(db)
        .await?;
    // The counter cache followed the three inserts.
    let ann = Author::find(ann.id).on(db).await?;
    Ok(Seed {
        ann,
        bob,
        p1,
        p3,
        rust,
        photo,
    })
}

fn names<T>(rows: &[T], f: impl Fn(&T) -> &str) -> Vec<String> {
    let mut out: Vec<String> = rows.iter().map(|row| f(row).to_owned()).collect();
    out.sort();
    out
}

async fn through_reads(db: &Db, s: &Seed) -> Result<()> {
    // has_many through a has_many with a polymorphic `as`: ann's posts' comments.
    let comments = s.ann.related(Author::comments).all().on(db).await?;
    assert_eq!(names(&comments, |c| &c.body), ["c1", "c2", "c3"]);
    assert!(s
        .bob
        .related(Author::comments)
        .all()
        .on(db)
        .await?
        .is_empty());

    // has_many through a join model, source defaulting to the singular.
    let tags = s.p1.related(Post::tags).all().on(db).await?;
    assert_eq!(names(&tags, |t| &t.name), ["orm", "rust"]);

    // Through two levels (posts, then taggings): a tag shared by two posts comes twice.
    let tags = s.ann.related(Author::tags).all().on(db).await?;
    assert_eq!(names(&tags, |t| &t.name), ["orm", "orm", "rust", "rust"]);

    // `source_type`: what a polymorphic source reaches, per target model.
    let photos = s.ann.related(Author::commented_photos).all().on(db).await?;
    assert_eq!(names(&photos, |p| &p.url), ["/1.jpg"]);
    assert!(s
        .bob
        .related(Author::commented_photos)
        .all()
        .on(db)
        .await?
        .is_empty());
    let posts = s.bob.related(Author::commented_posts).all().on(db).await?;
    assert_eq!(names(&posts, |p| &p.title), ["P1", "P2"]);
    let posts = s.ann.related(Author::commented_posts).all().on(db).await?;
    assert_eq!(names(&posts, |p| &p.title), ["P1"]);

    // has_one through has_one.
    let badge = s.ann.related(Author::badge).first().on(db).await?;
    assert_eq!(badge.map(|b| b.label), Some("gold".to_owned()));

    // Polymorphic `as` from the other side: the photo's comments, not the post's.
    let on_photo = s.photo.related(Photo::comments).all().on(db).await?;
    assert_eq!(names(&on_photo, |c| &c.body), ["c4"]);
    let on_p1 = s.p1.related(Post::comments).all().on(db).await?;
    assert_eq!(names(&on_p1, |c| &c.body), ["c1", "c2"]);
    Ok(())
}

async fn through_scopes(db: &Db) -> Result<()> {
    // The relation scope: `any`, `exists`, `missing`.
    let by = |cond| Author::query().filter(cond).order(Author::id);
    let who = |authors: Vec<Author>| authors.into_iter().map(|a| a.name).collect::<Vec<_>>();
    assert_eq!(
        who(by(Author::comments.any(Comment::body.eq("c3")))
            .all()
            .on(db)
            .await?),
        ["ann"]
    );
    // `missing` over a `through` is Rails' `where.missing` (a left join along the chain, D1046): ann's
    // P3 has no comment, so ann is missing though her other posts have some; `!exists()` is the
    // "no comment at all" answer.
    assert_eq!(
        who(by(Author::comments.missing()).all().on(db).await?),
        ["ann", "bob"]
    );
    assert_eq!(
        who(by(!Author::comments.exists()).all().on(db).await?),
        ["bob"]
    );
    // At most one comment per author, the newest.
    let newest = Comment::query()
        .limit_per(Comment::author_id, Comment::id.desc(), 1)
        .all()
        .on(db)
        .await?;
    let all = Comment::query().order(Comment::id).all().on(db).await?;
    let mut expected: Vec<(i64, i64)> = Vec::new();
    for c in &all {
        let a = c.author_id.get().to_owned();
        match expected.iter_mut().find(|e| e.0 == a) {
            Some(e) => c.id.get().clone_into(&mut e.1),
            None => expected.push((a, c.id.get().to_owned())),
        }
    }
    expected.sort_unstable();
    let got: Vec<(i64, i64)> = newest
        .iter()
        .map(|c| (c.author_id.get().to_owned(), c.id.get().to_owned()))
        .collect();
    assert_eq!(got, expected);
    // The recount: a counter column against the live related count (Rails `reset_counters`).
    assert_eq!(
        who(Author::query()
            .filter(Author::posts_count.ne(Author::posts.related_count()))
            .order(Author::id)
            .all()
            .on(db)
            .await?),
        Vec::<String>::new()
    );
    assert_eq!(
        who(Author::query()
            .filter(Author::posts.related_count().gt(0))
            .order(Author::id)
            .all()
            .on(db)
            .await?),
        ["ann"]
    );
    assert_eq!(
        who(by(Author::tags.exists()).distinct().all().on(db).await?),
        ["ann"]
    );
    assert_eq!(
        who(by(Author::commented_photos.exists())
            .distinct()
            .all()
            .on(db)
            .await?),
        ["ann"]
    );
    assert_eq!(
        who(by(Author::commented_posts.exists())
            .distinct()
            .all()
            .on(db)
            .await?),
        ["ann", "bob"]
    );
    assert_eq!(
        who(by(Author::badge.missing()).all().on(db).await?),
        ["bob"]
    );
    // Polymorphic `as` in a scope: photo comments are not post comments.
    assert_eq!(
        Photo::filter(Photo::comments.any(Comment::body.eq("c1")))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Post::filter(Post::comments.any(Comment::body.eq("c1")))
            .count()
            .on(db)
            .await?,
        1
    );
    Ok(())
}

async fn through_joins(db: &Db, s: &Seed) -> Result<()> {
    // A through join walks every link.
    let who: Vec<String> = Author::query()
        .joins(Author::comments)
        .filter(Comment::body.eq("c3"))
        .select(Author::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(who, ["ann"]);
    // Nested: `.joins(A::b).joins(B::c)`.
    let who: Vec<String> = Author::query()
        .joins(Author::posts)
        .joins(Post::comments)
        .filter(Comment::body.eq("c1"))
        .select(Author::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(who, ["ann"]);
    // Backwards, three tables.
    let titles: Vec<String> = Comment::query()
        .joins(Comment::author)
        .joins(Author::posts)
        .filter(Comment::body.eq("c4"))
        .order(Post::id)
        .select(Post::title)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles, ["P1", "P2", "P3"]);
    // Five tables deep, each join reading from the one before.
    let tags: Vec<String> = Comment::query()
        .joins(Comment::author)
        .joins(Author::posts)
        .joins(Post::taggings)
        .joins(Tagging::tag)
        .filter(Comment::body.eq("c4"))
        .distinct()
        .order(Tag::name)
        .select(Tag::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(tags, ["orm", "rust"]);
    // A left join keeps authors without a match.
    let rows: Vec<(String, i64)> = Author::query()
        .left_joins(Author::comments)
        .group(Author::name)
        .select((Author::name, count_of(Comment::id)))
        .order(Author::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(rows, [("ann".to_owned(), 3), ("bob".to_owned(), 0)]);
    let _ = s;
    Ok(())
}

async fn through_preload(db: &Db, s: &Seed) -> Result<()> {
    let authors = Author::query()
        .includes(Author::comments.order(Comment::id))
        .includes(Author::tags)
        .includes(Author::badge)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        names(authors[0].comments(), |c| &c.body),
        ["c1", "c2", "c3"]
    );
    assert!(authors[1].comments().is_empty());
    assert_eq!(authors[0].tags().len(), 4);
    assert_eq!(authors[0].badge().map(|b| b.label.as_str()), Some("gold"));
    assert!(authors[1].badge().is_none());

    // Nested: a through relation inside a preload, and a preload inside a through.
    let posts = Post::query()
        .includes(Post::tags.order(Tag::name))
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        posts[0]
            .tags()
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["orm", "rust"]
    );
    assert_eq!(posts[0].comments().len(), 2);
    assert_eq!(posts[2].comments().len(), 0);

    let authors = Author::query()
        .includes(Author::commented_posts.includes(Post::tags))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[1].commented_posts().len(), 2);
    assert_eq!(authors[1].commented_posts()[0].tags().len(), 2);

    let photos = Photo::query()
        .includes(Photo::comments)
        .all()
        .on(db)
        .await?;
    assert_eq!(photos[0].comments().len(), 1);
    let _ = s;
    Ok(())
}

async fn grouping(db: &Db) -> Result<()> {
    // `group` over a joined scope column.
    let rows: Vec<(String, i64)> = Post::query()
        .joins(Post::author)
        .group(Author::name)
        .select((Author::name, count()))
        .order(Author::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(rows, [("ann".to_owned(), 3)]);
    let rows: Vec<(String, i64)> = Author::query()
        .left_joins(Author::posts)
        .group(Author::name)
        .having(count_of(Post::id).gt(0))
        .select((Author::name, count_of(Post::id)))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows, [("ann".to_owned(), 3)]);
    // `Select::exists`: a grouped select asks whether any group is left.
    let busy = || {
        Post::query()
            .joins(Post::author)
            .group(Author::name)
            .having(count().gt(2))
            .select((Author::name, count()))
    };
    assert!(busy().exists().on(db).await?);
    let busier = Post::query()
        .joins(Post::author)
        .group(Author::name)
        .having(count().gt(3))
        .select((Author::name, count()));
    assert!(!busier.exists().on(db).await?);
    // Plain select too.
    assert!(Author::query().select(Author::name).exists().on(db).await?);
    assert!(
        !Author::filter(Author::name.eq("zed"))
            .select(Author::name)
            .exists()
            .on(db)
            .await?
    );
    Ok(())
}

async fn counters_and_dependents(db: &Db, s: &Seed) -> Result<()> {
    // counter_cache: inserts counted; a move changes both parents; a delete uncounts.
    assert_eq!(s.ann.posts_count, 3);
    let moved =
        s.p3.clone()
            .change()
            .set(Post::author_id, s.bob.id)
            .update()
            .on(db)
            .await?;
    assert_eq!(Author::find(s.ann.id).on(db).await?.posts_count, 2);
    assert_eq!(Author::find(s.bob.id).on(db).await?.posts_count, 1);
    // An update that leaves the parent alone changes nothing.
    moved
        .change()
        .set(Post::title, "P3b")
        .update()
        .on(db)
        .await?;
    assert_eq!(Author::find(s.bob.id).on(db).await?.posts_count, 1);

    // restrict: a tag that is still used cannot be deleted, and nothing changed.
    let refused = s.rust.clone().destroy().on(db).await;
    assert!(
        matches!(refused, Err(Error::ForeignKeyViolation(_))),
        "{refused:?}"
    );
    assert_eq!(Tag::query().count().on(db).await?, 2);

    // delete_all: the post's taggings and comments go in one statement each.
    s.p1.clone().destroy().on(db).await?;
    assert_eq!(Tagging::query().count().on(db).await?, 2);
    assert_eq!(
        names(&Comment::query().all().on(db).await?, |c| &c.body),
        ["c3", "c4"]
    );
    assert_eq!(Author::find(s.ann.id).on(db).await?.posts_count, 1);

    // delete: each comment is destroyed on its own.
    s.photo.clone().destroy().on(db).await?;
    assert_eq!(
        names(&Comment::query().all().on(db).await?, |c| &c.body),
        ["c3"]
    );

    // delete cascades through delete, which runs the post's own dependents; nullify clears
    // the profile's key without deleting it.
    Author::find(s.ann.id)
        .on(db)
        .await?
        .destroy()
        .on(db)
        .await?;
    assert_eq!(
        Post::filter(Post::author_id.eq(s.ann.id))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(Comment::query().count().on(db).await?, 0);
    let profile = Profile::query()
        .first()
        .on(db)
        .await?
        .expect("the profile stays");
    assert_eq!(profile.author_id, None);
    // The posts' taggings went with them, so nothing restricts the tag any more.
    let tag = Tag::query().first().on(db).await?.expect("a tag");
    tag.destroy().on(db).await?;
    Ok(())
}

async fn aliases(db: &Db) -> Result<()> {
    let ceo = Employee::new()
        .set(Employee::name, "ceo")
        .create()
        .on(db)
        .await?;
    let lead = Employee::new()
        .set(Employee::name, "lead")
        .set(Employee::manager_id, Some(ceo.id))
        .create()
        .on(db)
        .await?;
    Employee::new()
        .set(Employee::name, "dev")
        .set(Employee::manager_id, Some(lead.id))
        .create()
        .on(db)
        .await?;

    let rows: Vec<(String, String)> = Employee::query()
        .join_alias::<Manager, _, _>(Employee::manager)
        .select((Employee::name, Manager::col(Employee::name)))
        .order(Employee::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        rows,
        [
            ("lead".to_owned(), "ceo".to_owned()),
            ("dev".to_owned(), "lead".to_owned())
        ]
    );
    // The aliased side filters like any column.
    let under_ceo: Vec<String> = Employee::query()
        .join_alias::<Manager, _, _>(Employee::manager)
        .filter(Manager::col(Employee::name).eq("ceo"))
        .select(Employee::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(under_ceo, ["lead"]);
    // Two levels, left joins: the boss of the boss, missing for the top.
    let rows: Vec<(String, Option<String>)> = Employee::query()
        .left_join_alias::<Manager, _, _>(Employee::manager)
        .left_join_alias_from::<Manager, Boss, _, _>(Employee::manager)
        .select((Employee::name, Boss::col(Employee::name)))
        .order(Employee::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        rows,
        [
            ("ceo".to_owned(), None),
            ("lead".to_owned(), None),
            ("dev".to_owned(), Some("ceo".to_owned())),
        ]
    );
    // Reports via the has_many side, counted per manager through the alias.
    let rows: Vec<(String, i64)> = Employee::query()
        .join_alias::<Manager, _, _>(Employee::manager)
        .group(Manager::col(Employee::name))
        .select((Manager::col(Employee::name), count()))
        .order(Manager::col(Employee::name))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows, [("ceo".to_owned(), 1), ("lead".to_owned(), 1)]);
    Ok(())
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let s = seed(db, dialect).await?;
    through_reads(db, &s).await?;
    through_scopes(db).await?;
    through_joins(db, &s).await?;
    through_preload(db, &s).await?;
    grouping(db).await?;
    counters_and_dependents(db, &s).await?;
    aliases(db).await?;
    let (serial, int, text) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "bigint", "text"),
    };
    guide40::run(db, serial, int, text).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("a1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await?;
    for table in TABLES {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
