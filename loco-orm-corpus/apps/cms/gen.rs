//! Deterministic seed generator for cms over raw sqlx (CONVENTIONS section 1): anchors (SPEC 5.1),
//! shape rows (ids 100-999, SPEC 5.3) and bulk rows (ids from 1000, SPEC 5.2) at scale 1.
//! Timestamps are written in the text form ActiveRecord reads (`YYYY-MM-DD HH:MM:SS.ffffff`).

use chrono::{Duration, NaiveDate, NaiveDateTime};
use sha2::{Digest, Sha256};
use sqlx::{Connection, SqliteConnection};
use unicode_normalization::UnicodeNormalization;

pub fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 10, 27)
        .unwrap()
        .and_hms_opt(1, 30, 0)
        .unwrap()
}

pub fn ts(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

fn day(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

pub fn sha_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub fn digest(path: &str) -> String {
    sha_hex(path.nfc().collect::<String>().as_bytes())
}

pub const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE,
];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pct(&mut self, p: u64) -> bool {
        self.below(100) < p
    }
}

type R = Result<(), sqlx::Error>;

struct Seeder {
    c: SqliteConnection,
}

fn q(
    sql: &'static str,
) -> sqlx::query::Query<'static, sqlx::Sqlite, sqlx::sqlite::SqliteArguments> {
    sqlx::query(sql)
}

struct Pg {
    id: i64,
    site: i64,
    parent: Option<i64>,
    slug: String,
    path: String,
    depth: i64,
    position: i64,
    title: String,
    status: &'static str,
    publish_at: Option<NaiveDateTime>,
    published_at: Option<NaiveDateTime>,
    author: Option<i64>,
    metadata: String,
    created: NaiveDateTime,
}

impl Seeder {
    async fn site(&mut self, id: i64, host: &str, name: &str, tz: &str, settings: &str) -> R {
        let t = ts(day(2016, 3, 1) + Duration::days(id));
        q("INSERT INTO sites (id, host, name, default_locale, time_zone, settings, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(host).bind(name).bind("en").bind(tz).bind(settings).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn author(
        &mut self,
        id: i64,
        site: i64,
        email: &str,
        name: &str,
        role: i64,
        bio: Option<&str>,
    ) -> R {
        let t = ts(now() - Duration::days(400));
        q("INSERT INTO authors (id, site_id, email, display_name, role, bio, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(site).bind(email).bind(name).bind(role).bind(bio).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn page(&mut self, p: &Pg) -> R {
        let created = ts(p.created);
        q("INSERT INTO pages (id, site_id, parent_id, slug, path, path_digest, depth, position, title, status, publish_at, published_at, author_id, current_version_id, template, metadata, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,NULL,'default',?,0,?,?)")
            .bind(p.id).bind(p.site).bind(p.parent).bind(&p.slug).bind(&p.path).bind(digest(&p.path))
            .bind(p.depth).bind(p.position).bind(&p.title).bind(p.status)
            .bind(p.publish_at.map(ts)).bind(p.published_at.map(ts)).bind(p.author)
            .bind(&p.metadata).bind(&created).bind(&created)
            .execute(&mut self.c).await?;
        Ok(())
    }

    /// Insert version rows 1..=n for a page and point the page at the last one.
    async fn versions(
        &mut self,
        vid: &mut i64,
        page: i64,
        title: &str,
        author: Option<i64>,
        bodies: Vec<String>,
        created: NaiveDateTime,
    ) -> R {
        let n = bodies.len();
        let mut last = 0;
        for (i, body) in bodies.into_iter().enumerate() {
            let t = ts(created + Duration::hours(i as i64 + 1));
            q("INSERT INTO page_versions (id, page_id, version_number, title, body, body_format, author_id, change_note, created_at) VALUES (?,?,?,?,?,'markdown',?,?,?)")
                .bind(*vid).bind(page).bind(i as i64 + 1).bind(title).bind(body).bind(author)
                .bind(if i == 0 { None } else { Some(format!("revision {}", i + 1)) }).bind(&t)
                .execute(&mut self.c).await?;
            last = *vid;
            *vid += 1;
        }
        if n > 0 {
            q("UPDATE pages SET current_version_id = ? WHERE id = ?")
                .bind(last)
                .bind(page)
                .execute(&mut self.c)
                .await?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn post(
        &mut self,
        id: i64,
        site: i64,
        author: Option<i64>,
        slug: &str,
        title: &str,
        excerpt: Option<&str>,
        body: &str,
        status: &str,
        publish_at: Option<NaiveDateTime>,
        published_at: Option<NaiveDateTime>,
        views: i64,
        metadata: Option<&str>,
    ) -> R {
        let t = ts(published_at.or(publish_at).unwrap_or(now()) - Duration::days(1));
        q("INSERT INTO posts (id, site_id, author_id, slug, title, excerpt, body, status, publish_at, published_at, comments_count, view_count, metadata, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,0,?,?,0,?,?)")
            .bind(id).bind(site).bind(author).bind(slug).bind(title).bind(excerpt).bind(body)
            .bind(status).bind(publish_at.map(ts)).bind(published_at.map(ts)).bind(views)
            .bind(metadata).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn comment(
        &mut self,
        id: i64,
        on: &str,
        on_id: i64,
        parent: Option<i64>,
        name: &str,
        email: Option<&str>,
        body: &str,
        status: i64,
        ip: Option<&str>,
        created: NaiveDateTime,
    ) -> R {
        let t = ts(created);
        q("INSERT INTO comments (id, commentable_type, commentable_id, parent_id, author_name, author_email, body, status, ip_address, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(on).bind(on_id).bind(parent).bind(name).bind(email).bind(body)
            .bind(status).bind(ip).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn tag(&mut self, id: i64, site: i64, name: &str, slug: &str) -> R {
        let t = ts(now() - Duration::days(300));
        q("INSERT INTO tags (id, site_id, name, slug, taggings_count, created_at, updated_at) VALUES (?,?,?,?,0,?,?)")
            .bind(id).bind(site).bind(name).bind(slug).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn tagging(&mut self, id: i64, tag: i64, ty: &str, tid: i64, ctx: &str) -> R {
        q("INSERT INTO taggings (id, tag_id, taggable_type, taggable_id, context, created_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(tag).bind(ty).bind(tid).bind(ctx).bind(ts(now() - Duration::days(200)))
            .execute(&mut self.c).await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn attachment(
        &mut self,
        id: i64,
        site: i64,
        on: Option<(&str, i64)>,
        filename: &str,
        ctype: &str,
        size: i64,
        thumb: Option<Vec<u8>>,
        alt: Option<&str>,
    ) -> R {
        let t = ts(now() - Duration::days(100));
        q("INSERT INTO attachments (id, site_id, attachable_type, attachable_id, filename, content_type, byte_size, checksum, thumbnail, alt_text, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(site).bind(on.map(|o| o.0)).bind(on.map(|o| o.1)).bind(filename)
            .bind(ctype).bind(size).bind(sha_hex(filename.as_bytes())).bind(thumb).bind(alt)
            .bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn redirect(
        &mut self,
        id: i64,
        site: i64,
        from: &str,
        to: &str,
        status: i64,
        hits: i64,
        last_hit: Option<NaiveDateTime>,
    ) -> R {
        let t = ts(now() - Duration::days(50));
        q("INSERT INTO redirects (id, site_id, from_path, from_path_digest, to_path, status_code, hits, last_hit_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(site).bind(from).bind(digest(from)).bind(to).bind(status).bind(hits)
            .bind(last_hit.map(ts)).bind(&t).bind(&t)
            .execute(&mut self.c).await?;
        Ok(())
    }
}

fn lorem(n: usize) -> String {
    let line = "lorem ipsum dolor sit amet\n";
    let mut s = line.repeat(n / line.len() + 1);
    s.truncate(n);
    s
}

fn pg(
    id: i64,
    site: i64,
    parent: Option<(i64, &str, i64)>,
    slug: &str,
    title: &str,
    status: &'static str,
) -> Pg {
    let (path, depth) = match parent {
        Some((_, pp, pd)) => (format!("{pp}/{slug}"), pd + 1),
        None => (format!("/{slug}"), 0),
    };
    let published_at = (status == "published" || status == "archived")
        .then(|| day(2020, 1, 1) + Duration::days(id));
    Pg {
        id,
        site,
        parent: parent.map(|p| p.0),
        slug: slug.nfc().collect(),
        path: path.nfc().collect(),
        depth,
        position: 0,
        title: title.to_string(),
        status,
        publish_at: None,
        published_at,
        author: Some(if site == 1 { 1 } else { 4 }),
        metadata: "{}".into(),
        created: day(2019, 1, 1) + Duration::days(id),
    }
}

/// Seed `url` (a `sqlite:` URL whose schema Loco's migrations already created).
pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_with(url, seed, scale, &[]).await
}

/// SPEC 5.3 shapes, applied to generated rows (id >= 1000) before the counters are recomputed.
/// Unknown ids are ignored; S.tree.self_ref_50, S.blob.edge 1 MiB, S.rows.large_1e5,
/// S.str.large_1mb and S.time.* are not applied here.
async fn apply_shapes_big(s: &mut Seeder, shapes: &[String]) -> Result<(), sqlx::Error> {
    let on = |id: &str| shapes.iter().any(|x| x == id);
    if on("S.time.dst") || on("S.time.precision") {
        // publish_at inside the Berlin autumn overlap and spring gap, with micro fractions
        let at = [
            "2024-10-27 00:30:00.000000",
            "2024-10-27 01:00:00.000000",
            "2024-10-27 01:30:00.000001",
            "2025-03-30 00:59:59.999999",
            "2025-03-30 01:00:00.000000",
            "2025-03-30 01:30:00.000001",
            "2025-06-15 12:00:00.000001",
            "2038-01-19 03:14:07.123456",
        ];
        for (i, t) in at.iter().enumerate() {
            q("UPDATE posts SET publish_at = ? WHERE id = ?")
                .bind(*t)
                .bind(1000 + i as i64)
                .execute(&mut s.c)
                .await?;
        }
    }
    if on("S.str.large_1mb") || on("S.rows.large_1e5") {
        // dedicated page 200 on site 1 so the base steps keep their view of the anchors
        let p = pg(200, 1, None, "bulk-versions", "Bulk versions", "draft");
        s.page(&p).await?;
        if on("S.str.large_1mb") {
            q("INSERT INTO page_versions (id, page_id, version_number, title, body, body_format, author_id, change_note, created_at) VALUES (4999999, 200, 1, 'large', replace(hex(zeroblob(524288)), '0', 'a'), 'markdown', NULL, NULL, '2025-01-01 00:00:00.000000')")
                .execute(&mut s.c).await?;
        }
        if on("S.rows.large_1e5") {
            q("WITH RECURSIVE c(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM c WHERE i < 100001) INSERT INTO page_versions (id, page_id, version_number, title, body, body_format, author_id, change_note, created_at) SELECT 5000000 + i, 200, i, 'bulk', 'body ' || i, 'markdown', NULL, NULL, '2025-01-01 00:00:00.000000' FROM c")
                .execute(&mut s.c).await?;
        }
    }
    // S.tree.self_ref_50 is part of the base seed (pages 100..=149, depth 50).
    Ok(())
}

async fn apply_shapes(s: &mut Seeder, shapes: &[String]) -> Result<(), sqlx::Error> {
    let on = |id: &str| shapes.iter().any(|x| x == id);
    let c = &mut s.c;
    if on("S.null.heavy") {
        sqlx::query(
            "UPDATE posts SET excerpt = NULL, metadata = NULL, author_id = NULL WHERE id >= 1000",
        )
        .execute(&mut *c)
        .await?;
        sqlx::query("UPDATE comments SET author_email = NULL, ip_address = NULL WHERE id >= 1000")
            .execute(&mut *c)
            .await?;
        sqlx::query("UPDATE attachments SET alt_text = NULL, thumbnail = NULL WHERE id >= 1000")
            .execute(&mut *c)
            .await?;
    }
    if on("S.sort.ties") {
        sqlx::query("UPDATE posts SET published_at = '2025-01-01 12:00:00.000000' WHERE id IN (SELECT id FROM posts WHERE id >= 1000 AND status = 'published' ORDER BY id LIMIT 20)").execute(&mut *c).await?;
        sqlx::query("UPDATE pages SET position = 0 WHERE id >= 1000")
            .execute(&mut *c)
            .await?;
    }
    if on("S.int.bounds") {
        sqlx::query("UPDATE posts SET view_count = 9223372036854775807 WHERE id = (SELECT MIN(id) FROM posts WHERE id >= 1000)").execute(&mut *c).await?;
        sqlx::query("UPDATE attachments SET byte_size = 0 WHERE id >= 1000 AND id % 7 = 0")
            .execute(&mut *c)
            .await?;
    }
    if on("S.str.empty_ws") {
        sqlx::query("UPDATE comments SET body = CASE id % 3 WHEN 0 THEN '' WHEN 1 THEN '   ' ELSE char(9) || char(10) END WHERE id >= 1000 AND id % 11 = 0").execute(&mut *c).await?;
    }
    if on("S.str.quoting") {
        sqlx::query(r#"UPDATE comments SET body = CASE id % 3 WHEN 0 THEN 'it''s "quoted"' WHEN 1 THEN 'back\slash' ELSE '''); DROP TABLE x;--' END WHERE id >= 1000 AND id % 11 = 1"#).execute(&mut *c).await?;
    }
    if on("S.str.like_meta") {
        sqlx::query(r"UPDATE comments SET body = CASE id % 3 WHEN 0 THEN '100%' WHEN 1 THEN 'a_b' ELSE '50%_off\' END WHERE id >= 1000 AND id % 11 = 2").execute(&mut *c).await?;
    }
    if on("S.json.null") {
        sqlx::query("UPDATE posts SET metadata = 'null' WHERE id >= 1000 AND id % 4 = 0")
            .execute(&mut *c)
            .await?;
        sqlx::query("UPDATE pages SET metadata = 'null' WHERE id >= 1000 AND id % 4 = 0")
            .execute(&mut *c)
            .await?;
    }
    if on("S.json.structure") {
        let deep = format!("{}1{}", "[".repeat(20), "]".repeat(20));
        let vals = [
            "[]".to_string(),
            "{}".to_string(),
            deep,
            r#"{"a":"\u0000x"}"#.to_string(),
            "[1.0,1,9007199254740993]".to_string(),
        ];
        for (i, v) in vals.iter().enumerate() {
            sqlx::query("UPDATE posts SET metadata = ? WHERE id >= 1000 AND id % 10 = ?")
                .bind(v)
                .bind(i as i64 + 5)
                .execute(&mut *c)
                .await?;
            sqlx::query("UPDATE pages SET metadata = ? WHERE id >= 1000 AND id % 10 = ?")
                .bind(v)
                .bind(i as i64 + 5)
                .execute(&mut *c)
                .await?;
        }
    }
    let groups: [(&str, [&str; 3]); 3] = [
        (
            "S.uni.normalization",
            ["caf\u{e9}", "cafe\u{301}", "stra\u{df}e"],
        ),
        (
            "S.uni.astral",
            [
                "\u{1f980}",
                "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
                "\u{10348}",
            ],
        ),
        (
            "S.uni.bidi_invisible",
            [
                "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
                "a\u{200b}b",
                "\u{130}stanbul",
            ],
        ),
    ];
    let names: Vec<&str> = groups
        .iter()
        .filter(|(k, _)| on(k))
        .flat_map(|(_, v)| v.iter().copied())
        .collect();
    for (i, n) in names.iter().enumerate() {
        sqlx::query("UPDATE tags SET name = ? WHERE id >= 1000 AND id % ? = ?")
            .bind(*n)
            .bind(names.len() as i64 * 5)
            .bind(i as i64)
            .execute(&mut *c)
            .await?;
    }
    if on("S.blob.edge") {
        sqlx::query("UPDATE attachments SET thumbnail = CASE id % 3 WHEN 0 THEN x'' WHEN 1 THEN x'000000' ELSE NULL END WHERE id >= 1000 AND id % 6 < 3").execute(&mut *c).await?;
    }
    if on("S.rows.empty") {
        sqlx::query("PRAGMA defer_foreign_keys = ON")
            .execute(&mut *c)
            .await?;
        for t in [
            "taggings",
            "comments",
            "attachments",
            "redirects",
            "page_versions",
            "pages",
            "posts",
            "tags",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {t}")))
                .execute(&mut *c)
                .await?;
        }
    }
    Ok(())
}

pub async fn seed_with(
    url: &str,
    seed: u64,
    _scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    let mut s = Seeder {
        c: SqliteConnection::connect(url).await?,
    };
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut s.c)
        .await?;
    sqlx::query("BEGIN").execute(&mut s.c).await?;
    let mut rng = Rng(seed ^ 0xC0FFEE);
    let n = now();

    // --- sites, authors -------------------------------------------------------------------------
    s.site(
        1,
        "blog.example.test",
        "Example Blog",
        "Europe/Berlin",
        r#"{"comments":{"moderation":true},"nav_depth":3}"#,
    )
    .await?;
    s.site(
        2,
        "docs.example.test",
        "Example Docs",
        "America/New_York",
        "{}",
    )
    .await?;
    s.site(
        3,
        "empty.example.test",
        "Empty Site",
        "UTC",
        r#"{"archived":true}"#,
    )
    .await?;
    s.author(1, 1, "ada@example.test", "Ada", 2, Some("Ada writes."))
        .await?;
    s.author(2, 1, "ben@example.test", "Ben", 1, Some("Ben edits."))
        .await?;
    s.author(3, 1, "cy@example.test", "Cy", 0, None).await?;
    s.author(4, 2, "dee@example.test", "Dee", 2, Some("Dee documents."))
        .await?;

    // --- anchor pages -----------------------------------------------------------------------------
    struct A {
        id: i64,
        parent: Option<i64>,
        slug: &'static str,
        title: &'static str,
        status: &'static str,
        publish_at: Option<NaiveDateTime>,
        versions: usize,
        metadata: &'static str,
        position: i64,
        site: i64,
    }
    let anchors = vec![
        A {
            id: 1,
            parent: None,
            slug: "home",
            title: "Home",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: r#"{"nav":true,"seo":{"title":"Home"}}"#,
            position: 0,
            site: 1,
        },
        A {
            id: 2,
            parent: None,
            slug: "about",
            title: "About",
            status: "published",
            publish_at: None,
            versions: 3,
            metadata: r#"{"nav":true}"#,
            position: 1,
            site: 1,
        },
        A {
            id: 3,
            parent: Some(2),
            slug: "team",
            title: "Team",
            status: "published",
            publish_at: None,
            versions: 2,
            metadata: r#"{"nav":true,"order":["ada","ben"]}"#,
            position: 1,
            site: 1,
        },
        A {
            id: 4,
            parent: Some(2),
            slug: "history",
            title: "History",
            status: "draft",
            publish_at: None,
            versions: 1,
            metadata: "{}",
            position: 2,
            site: 1,
        },
        A {
            id: 5,
            parent: Some(3),
            slug: "ada",
            title: "Ada",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: "null",
            position: 1,
            site: 1,
        },
        A {
            id: 6,
            parent: None,
            slug: "café",
            title: "Café",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: r#"{"lang":"fr"}"#,
            position: 2,
            site: 1,
        },
        A {
            id: 7,
            parent: None,
            slug: "launch",
            title: "Launch",
            status: "scheduled",
            publish_at: Some(n - Duration::minutes(10)),
            versions: 1,
            metadata: "{}",
            position: 3,
            site: 1,
        },
        A {
            id: 8,
            parent: None,
            slug: "later",
            title: "Later",
            status: "scheduled",
            publish_at: Some(n + Duration::days(1)),
            versions: 1,
            metadata: "{}",
            position: 4,
            site: 1,
        },
        A {
            id: 9,
            parent: Some(2),
            slug: "old",
            title: "Old",
            status: "archived",
            publish_at: None,
            versions: 2,
            metadata: r#"{"big":9007199254740993}"#,
            position: 3,
            site: 1,
        },
        A {
            id: 10,
            parent: None,
            slug: "100%_real",
            title: "100% Real",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: r#"{"tags":["a","b"],"nav":false}"#,
            position: 5,
            site: 1,
        },
        A {
            id: 11,
            parent: None,
            slug: "guides",
            title: "Guides",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: "{}",
            position: 0,
            site: 2,
        },
        A {
            id: 12,
            parent: None,
            slug: "longread",
            title: "Longread",
            status: "published",
            publish_at: None,
            versions: 2,
            metadata: r#"{"words":180000}"#,
            position: 6,
            site: 1,
        },
        A {
            id: 13,
            parent: Some(1),
            slug: "2024",
            title: "2024",
            status: "published",
            publish_at: None,
            versions: 1,
            metadata: "{}",
            position: 1,
            site: 1,
        },
    ];
    // (path, depth) of anchors by id for children
    let mut info: std::collections::HashMap<i64, (String, i64)> = Default::default();
    let mut pages_anchor: Vec<Pg> = Vec::new();
    for a in &anchors {
        let parent = a.parent.map(|p| {
            let (pp, pd) = info[&p].clone();
            (p, pp, pd)
        });
        let parent_ref = parent.as_ref().map(|(i, p, d)| (*i, p.as_str(), *d));
        let mut p = pg(a.id, a.site, parent_ref, a.slug, a.title, a.status);
        p.position = a.position;
        p.publish_at = a.publish_at;
        p.metadata = a.metadata.to_string();
        info.insert(a.id, (p.path.clone(), p.depth));
        pages_anchor.push(p);
    }
    for p in &pages_anchor {
        s.page(p).await?;
    }
    let mut vid = 1i64;
    for a in &anchors {
        let p = pages_anchor.iter().find(|p| p.id == a.id).unwrap();
        let bodies: Vec<String> = (1..=a.versions)
            .map(|v| {
                if a.id == 12 && v == 2 {
                    lorem(1_048_576)
                } else {
                    format!("# {}\n\nBody of {} v{}\n", a.title, a.slug, v)
                }
            })
            .collect();
        s.versions(&mut vid, a.id, a.title, p.author, bodies, p.created)
            .await?;
    }

    // --- shape pages: chain 100-149, ties 150-152 -------------------------------------------------
    let mut vid_shape = 100i64;
    let mut parent = (1i64, "/home".to_string(), 0i64);
    for i in 1..=50i64 {
        let id = 99 + i;
        let slug = format!("d{i:02}");
        let mut p = pg(
            id,
            1,
            Some((parent.0, &parent.1, parent.2)),
            &slug,
            &format!("Depth {i}"),
            "published",
        );
        p.position = 5;
        s.page(&p).await?;
        s.versions(
            &mut vid_shape,
            id,
            &p.title,
            p.author,
            vec![format!("depth {i}\n")],
            p.created,
        )
        .await?;
        parent = (id, p.path.clone(), p.depth);
    }
    for (i, slug) in ["t1", "t2", "t3"].iter().enumerate() {
        let id = 150 + i as i64;
        let mut p = pg(
            id,
            2,
            Some((11, "/guides", 0)),
            slug,
            &format!("Tie {slug}"),
            "published",
        );
        p.position = 0;
        s.page(&p).await?;
        s.versions(
            &mut vid_shape,
            id,
            &p.title,
            p.author,
            vec!["tie\n".into()],
            p.created,
        )
        .await?;
    }

    // --- anchor posts -----------------------------------------------------------------------------
    let u = |y, m, d, h| day(y, m, d) + Duration::hours(h);
    s.post(
        1,
        1,
        Some(1),
        "hello-world",
        "Hello World",
        Some("A first post."),
        "Hello, world.\n",
        "published",
        None,
        Some(u(2023, 1, 10, 9)),
        1500,
        Some(r#"{"featured":true}"#),
    )
    .await?;
    s.post(
        2,
        1,
        Some(2),
        "dst-notes",
        "DST Notes",
        None,
        "Clocks change.\n",
        "published",
        None,
        Some(u(2024, 3, 31, 1)),
        42,
        None,
    )
    .await?;
    s.post(
        3,
        1,
        Some(3),
        "draft-ideas",
        "Draft Ideas",
        None,
        "Ideas.\n",
        "draft",
        None,
        None,
        0,
        Some("{}"),
    )
    .await?;
    s.post(
        4,
        1,
        Some(2),
        "coming-soon",
        "Coming Soon",
        None,
        "Soon.\n",
        "scheduled",
        Some(n + Duration::hours(2)),
        None,
        0,
        Some(r#"{"featured":false}"#),
    )
    .await?;
    s.post(
        5,
        1,
        Some(1),
        "big-counter",
        "Big Counter",
        Some("Counters."),
        "Counting.\n",
        "published",
        None,
        Some(u(2023, 6, 1, 0)),
        9223372036854775000,
        Some(r#"{"featured":true,"series":{"name":"Counters","part":2}}"#),
    )
    .await?;
    s.post(
        6,
        1,
        Some(3),
        "due-post",
        "Due Post",
        None,
        "Due.\n",
        "scheduled",
        Some(n - Duration::minutes(1)),
        None,
        0,
        None,
    )
    .await?;
    s.post(
        7,
        2,
        Some(4),
        "docs-news",
        "Docs News",
        None,
        "News.\n",
        "published",
        None,
        Some(u(2024, 1, 1, 0)),
        7,
        Some("null"),
    )
    .await?;
    s.post(
        8,
        1,
        None,
        "orphan-author",
        "Orphan Author",
        None,
        "Orphan.\n",
        "published",
        None,
        Some(u(2022, 2, 2, 0)),
        3,
        Some("{}"),
    )
    .await?;

    // --- shape posts: ties 100-119, json 120-129, bigint 130, dst 140-141 --------------------------
    let tie = u(2024, 6, 1, 12);
    for i in 0..20i64 {
        s.post(
            100 + i,
            1,
            Some(1 + i % 3),
            &format!("tie-{i:02}"),
            &format!("Tie {i:02}"),
            None,
            "tie\n",
            "published",
            None,
            Some(tie),
            i,
            Some(r#"{"featured":false}"#),
        )
        .await?;
    }
    let mut deep = String::from("1");
    for _ in 0..20 {
        deep = format!(r#"{{"k":{deep}}}"#);
    }
    let json_shapes: Vec<(&str, String)> = vec![
        ("json-array", "[]".into()),
        ("json-deep", deep),
        ("json-dup", r#"{"a":1,"a":2}"#.into()),
        ("json-nul", r#"{"s":"\u0000"}"#.into()),
        ("json-big", r#"{"big":9007199254740993}"#.into()),
        ("json-float", r#"{"n":1.0}"#.into()),
        ("json-int", r#"{"n":1}"#.into()),
        ("json-featured-str", r#"{"featured":"true"}"#.into()),
        (
            "json-featured-true",
            r#"{"featured":true,"series":{"name":"Counters","part":1}}"#.into(),
        ),
        (
            "json-series-other",
            r#"{"series":{"name":"Other","part":9}}"#.into(),
        ),
    ];
    for (i, (slug, m)) in json_shapes.iter().enumerate() {
        s.post(
            120 + i as i64,
            1,
            Some(1),
            slug,
            slug,
            None,
            "json shape\n",
            "published",
            None,
            Some(u(2021, 1, 1 + i as u32, 0)),
            5,
            Some(m),
        )
        .await?;
    }
    s.post(
        130,
        1,
        Some(2),
        "bigint-max",
        "Bigint Max",
        None,
        "max\n",
        "published",
        None,
        Some(u(2021, 2, 1, 0)),
        i64::MAX,
        Some("{}"),
    )
    .await?;
    let t = day(2024, 10, 27) + Duration::minutes(30) + Duration::microseconds(1);
    s.post(
        140,
        1,
        Some(2),
        "dst-overlap",
        "DST overlap",
        None,
        "x\n",
        "scheduled",
        Some(t),
        None,
        0,
        None,
    )
    .await?;
    let t =
        day(2025, 3, 30) + Duration::hours(1) + Duration::minutes(30) + Duration::microseconds(1);
    s.post(
        141,
        1,
        Some(2),
        "dst-gap",
        "DST gap",
        None,
        "x\n",
        "scheduled",
        Some(t),
        None,
        0,
        None,
    )
    .await?;

    // --- comments (anchors, shapes) ---------------------------------------------------------------
    let c0 = day(2024, 10, 1);
    let anchors_c: [(i64, &str, i64, Option<i64>, &str, i64); 9] = [
        (1, "Post", 1, None, "Reader A", 1),
        (2, "Post", 1, Some(1), "Reader B", 1),
        (3, "Post", 1, Some(2), "Reader A", 1),
        (4, "Post", 1, None, "Spammer", 2),
        (5, "Post", 1, Some(1), "Reader C", 0),
        (6, "Post", 2, None, "Reader D", 1),
        (7, "Page", 2, None, "Reader E", 1),
        (8, "Page", 2, Some(7), "Reader F", 3),
        (9, "Post", 3, None, "Reader G", 0),
    ];
    for (id, on, oid, parent, name, st) in anchors_c {
        let email = (id % 2 == 1).then(|| format!("reader{id}@example.test"));
        s.comment(
            id,
            on,
            oid,
            parent,
            name,
            email.as_deref(),
            &format!("Comment {id}"),
            st,
            None,
            c0 + Duration::hours(id),
        )
        .await?;
    }
    let big_body_a = "x".repeat(65535);
    let big_body_b = "y".repeat(65537);
    let shape_bodies: Vec<String> = vec![
        String::new(),
        "   ".into(),
        r#"it's "quoted" \ back\slash"#.into(),
        "50% off_sale".into(),
        big_body_a,
        big_body_b,
    ];
    for (i, b) in shape_bodies.iter().enumerate() {
        s.comment(
            100 + i as i64,
            "Post",
            2,
            None,
            "Shape",
            None,
            b,
            1,
            None,
            c0 + Duration::hours(100 + i as i64),
        )
        .await?;
    }
    for i in 0..30i64 {
        s.comment(
            200 + i,
            "Post",
            1,
            None,
            "Bot",
            None,
            &format!("buy {i}"),
            i % 2,
            Some("203.0.113.7"),
            c0 + Duration::hours(200 + i),
        )
        .await?;
    }

    // --- tags, taggings -----------------------------------------------------------------------------
    for (id, site, name, slug) in [
        (1, 1, "Rust", "rust"),
        (2, 1, "Databases", "databases"),
        (3, 1, "Straße", "straße"),
        (4, 1, "Unused", "unused"),
        (5, 2, "Rust", "rust"),
        (100, 1, "Café", "café"),
    ] {
        s.tag(id, site, name, slug).await?;
    }
    let tg = [
        (1, 1, "Post", 1, "tags"),
        (2, 1, "Post", 2, "tags"),
        (3, 1, "Page", 2, "tags"),
        (4, 1, "Attachment", 1, "tags"),
        (5, 2, "Post", 1, "tags"),
        (6, 2, "Page", 12, "tags"),
        (7, 2, "Post", 5, "topics"),
        (8, 3, "Page", 6, "tags"),
        (9, 5, "Post", 7, "tags"),
    ];
    for (id, tag, ty, tid, ctx) in tg {
        s.tagging(id, tag, ty, tid, ctx).await?;
    }

    // --- attachments ----------------------------------------------------------------------------------
    s.attachment(
        1,
        1,
        Some(("Post", 1)),
        "hero.png",
        "image/png",
        204800,
        Some(PNG_1X1.to_vec()),
        Some("Hero"),
    )
    .await?;
    s.attachment(
        2,
        1,
        Some(("Page", 2)),
        "team photo (1).jpg",
        "image/jpeg",
        5368709120,
        None,
        None,
    )
    .await?;
    s.attachment(
        3,
        1,
        None,
        "100%_off.pdf",
        "application/pdf",
        0,
        Some(vec![]),
        None,
    )
    .await?;
    s.attachment(
        4,
        1,
        None,
        "nul.bin",
        "application/octet-stream",
        3,
        Some(vec![0, 0xFF, 0]),
        None,
    )
    .await?;
    s.attachment(
        5,
        2,
        Some(("Post", 7)),
        "東京.png",
        "image/png",
        1024,
        None,
        None,
    )
    .await?;
    let mut rnd_bytes = vec![0u8; 1_048_576];
    for chunk in rnd_bytes.chunks_mut(8) {
        let v = rng.next().to_le_bytes();
        let l = chunk.len();
        chunk.copy_from_slice(&v[..l]);
    }
    s.attachment(
        100,
        1,
        None,
        "random.bin",
        "application/octet-stream",
        1_048_576,
        Some(rnd_bytes),
        None,
    )
    .await?;
    s.attachment(
        101,
        1,
        None,
        "a100%_b.txt",
        "text/plain",
        12,
        None,
        Some("like meta"),
    )
    .await?;
    s.attachment(102, 1, None, "100%x.txt", "text/plain", 12, None, None)
        .await?;
    s.attachment(
        103,
        1,
        None,
        "re\u{0301}sume\u{0301} \u{202E}fdp.txt",
        "text/plain",
        5,
        None,
        None,
    )
    .await?;
    s.attachment(
        104,
        1,
        None,
        "🦀.png",
        "image/png",
        5,
        Some(vec![1, 2, 3]),
        None,
    )
    .await?;

    // --- redirects ----------------------------------------------------------------------------------------
    let rd = [
        (1, "/old-about", "/about", 301, 10),
        (2, "/a", "/b", 302, 0),
        (3, "/b", "/c", 301, 0),
        (4, "/c", "/about", 301, 0),
        (5, "/loop1", "/loop2", 301, 0),
        (6, "/loop2", "/loop1", 301, 0),
        (7, "/hot", "/home", 308, 0),
    ];
    for (id, f, t, st, h) in rd {
        s.redirect(id, 1, f, t, st, h, (id == 1).then(|| n - Duration::days(1)))
            .await?;
    }

    // --- bulk (ids from 1000) -----------------------------------------------------------------------------
    // authors
    let mut authors_by_site: [Vec<i64>; 3] = [vec![1, 2, 3], vec![4], vec![]];
    for i in 0..20i64 {
        let id = 1000 + i;
        let site = if rng.pct(70) { 1 } else { 2 };
        let role = match rng.below(100) {
            0..=69 => 0,
            70..=94 => 1,
            _ => 2,
        };
        s.author(
            id,
            site,
            &format!("author{id}@example.test"),
            &format!("Author {id}"),
            role,
            None,
        )
        .await?;
        authors_by_site[site as usize - 1].push(id);
    }
    // pages
    let mut pages: Vec<(i64, i64, String, i64, i64)> = Vec::new(); // id, site, path, depth, children
    let mut next_vid = 1000i64;
    let mut roots = [0u32; 2];
    for i in 0..1000i64 {
        let id = 1000 + i;
        let site: i64 = if rng.pct(70) { 1 } else { 2 };
        let si = site as usize - 1;
        let mut parent_pick: Option<usize> = None;
        if roots[si] < 30 {
            roots[si] += 1;
        } else {
            for _ in 0..40 {
                let cand = rng.below(pages.len() as u64) as usize;
                if pages[cand].1 == site && pages[cand].3 < 6 && pages[cand].4 < 8 {
                    parent_pick = Some(cand);
                    break;
                }
            }
            if parent_pick.is_none() {
                roots[si] += 1;
            }
        }
        let (slug, parent, position) = match parent_pick {
            Some(ix) => {
                pages[ix].4 += 1;
                (
                    format!("p{id}"),
                    Some((pages[ix].0, pages[ix].2.clone(), pages[ix].3)),
                    pages[ix].4,
                )
            }
            None => (format!("r{id}"), None, roots[si] as i64),
        };
        let status: &'static str = match rng.below(100) {
            0..=14 => "draft",
            15..=19 => "scheduled",
            20..=89 => "published",
            _ => "archived",
        };
        let mut p = pg(
            id,
            site,
            parent.as_ref().map(|(a, b, c)| (*a, b.as_str(), *c)),
            &slug,
            &format!("Page {id}"),
            status,
        );
        p.position = position;
        p.author = Some(authors_by_site[si][rng.below(authors_by_site[si].len() as u64) as usize]);
        if status == "scheduled" {
            p.publish_at = Some(n + Duration::hours(rng.below(200) as i64 - 100));
        }
        if status == "published" || status == "archived" {
            p.published_at = Some(day(2018, 1, 1) + Duration::days(rng.below(2000) as i64));
        }
        p.metadata = match rng.below(100) {
            0..=49 => "{}".into(),
            50..=94 => format!(r#"{{"nav":{},"weight":{}}}"#, rng.pct(50), rng.below(10)),
            _ => "null".into(),
        };
        p.created = day(2018, 1, 1) + Duration::days(rng.below(2000) as i64);
        s.page(&p).await?;
        // versions: geometric mean ~3, 1..10
        let mut nv = 1;
        while nv < 10 && rng.pct(67) {
            nv += 1;
        }
        let bodies: Vec<String> = (0..nv)
            .map(|_| lorem(200 + (rng.below(100) * rng.below(100) * 2) as usize))
            .collect();
        let (title, author, created) = (p.title.clone(), p.author, p.created);
        s.versions(&mut next_vid, id, &title, author, bodies, created)
            .await?;
        pages.push((id, site, p.path, p.depth, 0));
    }
    // posts
    let mut post_ids: Vec<(i64, i64)> = vec![
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 1),
        (6, 1),
        (7, 2),
        (8, 1),
    ];
    for i in 0..2000i64 {
        let id = 1000 + i;
        let site: i64 = if rng.pct(70) { 1 } else { 2 };
        let si = site as usize - 1;
        let status = match rng.below(100) {
            0..=14 => "draft",
            15..=19 => "scheduled",
            20..=89 => "published",
            _ => "archived",
        };
        let author = if rng.pct(10) {
            None
        } else {
            Some(authors_by_site[si][rng.below(authors_by_site[si].len() as u64) as usize])
        };
        let publish_at =
            (status == "scheduled").then(|| n + Duration::hours(rng.below(200) as i64 - 100));
        let published_at = (status == "published" || status == "archived")
            .then(|| day(2016, 3, 1) + Duration::seconds(rng.below(8_000 * 86_400 / 10) as i64));
        let meta = if rng.pct(10) {
            None
        } else {
            Some(format!(
                r#"{{"featured":{},"rank":{}}}"#,
                rng.pct(20),
                rng.below(100)
            ))
        };
        let excerpt = rng.pct(70).then(|| format!("Excerpt {id}"));
        let views = rng.below(100_000) as i64;
        s.post(
            id,
            site,
            author,
            &format!("post-{id}"),
            &format!("Post {id}"),
            excerpt.as_deref(),
            &lorem(100 + rng.below(1500) as usize),
            status,
            publish_at,
            published_at,
            views,
            meta.as_deref(),
        )
        .await?;
        post_ids.push((id, site));
    }
    // comments
    let mut cs: Vec<(i64, String, i64, i64)> = Vec::new(); // id, type, commentable, depth
    for i in 0..8000i64 {
        let id = 1000 + i;
        let status = match rng.below(100) {
            0..=14 => 0,
            15..=89 => 1,
            90..=97 => 2,
            _ => 3,
        };
        let reply = i >= 5600 && !cs.is_empty();
        let (ty, on, parent, depth) = if reply {
            let mut pick = None;
            for _ in 0..20 {
                let c = &cs[rng.below(cs.len() as u64) as usize];
                if c.3 < 5 {
                    pick = Some(c.clone());
                    break;
                }
            }
            match pick {
                Some(c) => (c.1.clone(), c.2, Some(c.0), c.3 + 1),
                None => (
                    "Post".to_string(),
                    post_ids[rng.below(post_ids.len() as u64) as usize].0,
                    None,
                    1,
                ),
            }
        } else if rng.below(7) < 6 {
            (
                "Post".to_string(),
                post_ids[rng.below(post_ids.len() as u64) as usize].0,
                None,
                1,
            )
        } else {
            let p = &pages[rng.below(pages.len() as u64) as usize];
            ("Page".to_string(), p.0, None, 1)
        };
        let email = rng.pct(70).then(|| format!("reader{id}@example.test"));
        let ip = rng
            .pct(70)
            .then(|| format!("10.0.{}.{}", rng.below(256), rng.below(256)));
        s.comment(
            id,
            &ty,
            on,
            parent,
            &format!("Reader {id}"),
            email.as_deref(),
            &format!("Comment {id} {}", lorem(20 + rng.below(200) as usize)),
            status,
            ip.as_deref(),
            day(2024, 1, 1) + Duration::minutes(i * 50),
        )
        .await?;
        cs.push((id, ty, on, depth));
    }
    // tags (Zipf-ish usage)
    let mut tag_ids: Vec<(i64, i64)> = Vec::new();
    for i in 0..200i64 {
        let id = 1000 + i;
        let site: i64 = if rng.pct(70) { 1 } else { 2 };
        s.tag(id, site, &format!("Tag {id}"), &format!("tag-{id}"))
            .await?;
        tag_ids.push((id, site));
    }
    let mut seen: std::collections::HashSet<(i64, String, i64, String)> = Default::default();
    let atts_base = 1000i64;
    let n_att = 500i64;
    for i in 0..6000i64 {
        let id = 1000 + i;
        // Zipf-ish: index = floor(len * u^3)
        let u = rng.below(1_000_000) as f64 / 1_000_000.0;
        let (tag, site) = tag_ids[((tag_ids.len() as f64) * u * u * u) as usize];
        let (ty, tid) = match rng.below(100) {
            0..=74 => {
                let c: Vec<_> = post_ids.iter().filter(|p| p.1 == site).collect();
                ("Post", c[rng.below(c.len() as u64) as usize].0)
            }
            75..=94 => {
                let c: Vec<_> = pages.iter().filter(|p| p.1 == site).collect();
                ("Page", c[rng.below(c.len() as u64) as usize].0)
            }
            _ => ("Attachment", atts_base + rng.below(n_att as u64) as i64),
        };
        if ty == "Attachment" {
            // attachments are created below; site checked afterwards by construction (same-site only)
        }
        let ctx = if rng.pct(10) { "topics" } else { "tags" };
        if seen.insert((tag, ty.to_string(), tid, ctx.to_string())) {
            // defer attachment taggings until attachments exist and have a matching site
            if ty == "Attachment" {
                continue;
            }
            s.tagging(1000 + i, tag, ty, tid, ctx).await?;
        }
    }
    // attachments
    let mut att_site: Vec<(i64, i64)> = Vec::new();
    for i in 0..n_att {
        let id = atts_base + i;
        let site: i64 = if rng.pct(70) { 1 } else { 2 };
        let on = if rng.pct(40) {
            None
        } else if rng.pct(75) {
            let c: Vec<_> = post_ids.iter().filter(|p| p.1 == site).collect();
            Some(("Post", c[rng.below(c.len() as u64) as usize].0))
        } else {
            let c: Vec<_> = pages.iter().filter(|p| p.1 == site).collect();
            Some(("Page", c[rng.below(c.len() as u64) as usize].0))
        };
        let thumb = match rng.below(100) {
            0..=29 => None,
            30..=31 => Some(vec![]),
            _ => Some(PNG_1X1.to_vec()),
        };
        let alt = rng.pct(50).then(|| format!("Alt {id}"));
        s.attachment(
            id,
            site,
            on,
            &format!("file{id}.png"),
            "image/png",
            rng.below(10_000_000) as i64,
            thumb,
            alt.as_deref(),
        )
        .await?;
        att_site.push((id, site));
    }
    // attachment taggings: ids 7000+, same-site tag
    for i in 0..300i64 {
        let (aid, site) = att_site[rng.below(att_site.len() as u64) as usize];
        let c: Vec<_> = tag_ids.iter().filter(|t| t.1 == site).collect();
        let tag = c[rng.below(c.len() as u64) as usize].0;
        if seen.insert((tag, "Attachment".into(), aid, "tags".into())) {
            s.tagging(7000 + i, tag, "Attachment", aid, "tags").await?;
        }
    }
    // redirects
    for i in 0..300i64 {
        let id = 1000 + i;
        let site: i64 = if rng.pct(70) { 1 } else { 2 };
        s.redirect(
            id,
            site,
            &format!("/old/{id}"),
            &format!("/new/{id}"),
            301,
            rng.below(1000) as i64,
            None,
        )
        .await?;
    }

    apply_shapes_big(&mut s, shapes).await?;
    apply_shapes(&mut s, shapes).await?;

    // --- counters (inv06, inv07) ----------------------------------------------------------------------------
    sqlx::query("UPDATE posts SET comments_count = (SELECT COUNT(*) FROM comments c WHERE c.commentable_type = 'Post' AND c.commentable_id = posts.id AND c.status = 1)")
        .execute(&mut s.c).await?;
    sqlx::query("UPDATE tags SET taggings_count = (SELECT COUNT(*) FROM taggings t WHERE t.tag_id = tags.id)")
        .execute(&mut s.c).await?;
    sqlx::query("COMMIT").execute(&mut s.c).await?;
    Ok(())
}
