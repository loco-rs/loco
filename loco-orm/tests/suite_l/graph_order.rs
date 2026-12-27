//! What a [`Graph`] writes when one method is called twice, or two of them in either order. Every
//! expected row here is what Rails 8.1.4.1 writes for the same assignments, unless the test says
//! otherwise.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::{raw, Destroy, Graph, Sibling};

use crate::common;

#[model(table_name = "go_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "go_kinds")]
pub struct Kind {
    pub id: Id<Kind>,
    pub name: String,
}

#[model(table_name = "go_members")]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
#[belongs_to(kind: Kind, foreign_key = kind_id)]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub tag_id: Option<Id<Tag>>,
    pub kind_id: Option<Id<Kind>>,
}

#[model(table_name = "go_details")]
#[belongs_to(member: Member, foreign_key = member_id)]
#[belongs_to(billing: Tag, foreign_key = billing_id)]
#[belongs_to(shipping: Tag, foreign_key = shipping_id)]
#[has_one(tag: Tag, through = member)]
#[has_one(kind: Kind, through = member)]
#[has_one(pass: Pass, foreign_key = detail_id)]
#[has_one(pass_tag: Tag, through = pass, source = tag)]
#[has_one(pass_kind: Kind, through = pass, source = kind)]
#[has_many(notes: Note, foreign_key = detail_id, autosave)]
#[has_many(links: Link, foreign_key = detail_id)]
#[has_many(linked: Tag, through = links, source = tag)]
#[has_and_belongs_to_many(kinds: Kind, join_table = "go_details_kinds")]
pub struct Detail {
    pub id: Id<Detail>,
    pub member_id: Option<Id<Member>>,
    pub billing_id: Option<Id<Tag>>,
    pub shipping_id: Option<Id<Tag>>,
    #[polymorphic(Tag, Kind)]
    pub subject: Option<DetailSubject>,
}

#[model(table_name = "go_passes")]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
#[belongs_to(kind: Kind, foreign_key = kind_id)]
pub struct Pass {
    pub id: Id<Pass>,
    pub detail_id: Option<Id<Detail>>,
    pub tag_id: Option<Id<Tag>>,
    pub kind_id: Option<Id<Kind>>,
    pub note: Option<String>,
}

#[model(table_name = "go_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub detail_id: Option<Id<Detail>>,
    pub name: String,
}

#[model(table_name = "go_links")]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
pub struct Link {
    pub id: Id<Link>,
    pub detail_id: Option<Id<Detail>>,
    pub tag_id: Option<Id<Tag>>,
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            ("go_tags", "name TEXT NOT NULL"),
            ("go_kinds", "name TEXT NOT NULL"),
            ("go_members", "name TEXT, tag_id BIGINT, kind_id BIGINT"),
            (
                "go_details",
                "member_id BIGINT, billing_id BIGINT, shipping_id BIGINT, subject_type TEXT, subject_id BIGINT",
            ),
            (
                "go_passes",
                "detail_id BIGINT, tag_id BIGINT, kind_id BIGINT, note TEXT",
            ),
            ("go_notes", "detail_id BIGINT, name TEXT NOT NULL"),
            ("go_links", "detail_id BIGINT, tag_id BIGINT"),
        ] {
            run(db, &format!("CREATE TABLE {table} ({id}, {columns})")).await;
        }
        run(
            db,
            "CREATE TABLE go_details_kinds (detail_id BIGINT NOT NULL, kind_id BIGINT NOT NULL)",
        )
        .await;
    }
    out
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

/// Empty every table and start its keys again.
async fn clean(db: &Db) {
    let tables = [
        "go_tags",
        "go_kinds",
        "go_members",
        "go_details",
        "go_passes",
        "go_notes",
        "go_links",
    ];
    run(db, "DELETE FROM go_details_kinds").await;
    for table in tables {
        if db.dialect() == loco_orm::Dialect::Postgres {
            run(db, &format!("TRUNCATE {table} RESTART IDENTITY")).await;
        } else {
            run(db, &format!("DELETE FROM {table}")).await;
            run(
                db,
                &format!("DELETE FROM sqlite_sequence WHERE name = '{table}'"),
            )
            .await;
        }
    }
}

fn n<T>(id: Option<Id<T>>) -> String {
    id.map_or_else(|| "-".to_owned(), |id| id.into_inner().to_string())
}

/// Every row of every table that has one, `-` for NULL.
async fn dump(db: &Db) -> String {
    let mut out = Vec::new();
    let mut put = |table: &str, rows: Vec<String>| {
        if !rows.is_empty() {
            out.push(format!("{table}: {}", rows.join(", ")));
        }
    };
    let tags = Tag::query().order(Tag::id).all().on(db).await.unwrap();
    put("tags", tags.into_iter().map(|t| t.name).collect());
    let kinds = Kind::query().order(Kind::id).all().on(db).await.unwrap();
    put("kinds", kinds.into_iter().map(|t| t.name).collect());
    let members = Member::query()
        .order(Member::id)
        .all()
        .on(db)
        .await
        .unwrap();
    put(
        "members",
        members
            .into_iter()
            .map(|m| {
                let name = m.name.unwrap_or_else(|| "-".to_owned());
                format!("{name} tag={} kind={}", n(m.tag_id), n(m.kind_id))
            })
            .collect(),
    );
    let details = Detail::query()
        .order(Detail::id)
        .all()
        .on(db)
        .await
        .unwrap();
    put(
        "details",
        details
            .into_iter()
            .map(|d| {
                let subject = match &d.subject {
                    None => "-".to_owned(),
                    Some(DetailSubject::Tag(id)) => format!("Tag {}", id.into_inner()),
                    Some(DetailSubject::Kind(id)) => format!("Kind {}", id.into_inner()),
                };
                format!(
                    "member={} billing={} shipping={} subject={subject}",
                    n(d.member_id),
                    n(d.billing_id),
                    n(d.shipping_id)
                )
            })
            .collect(),
    );
    let passes = Pass::query().order(Pass::id).all().on(db).await.unwrap();
    put(
        "passes",
        passes
            .into_iter()
            .map(|p| {
                let note = p.note.unwrap_or_else(|| "-".to_owned());
                format!(
                    "{note} of={} tag={} kind={}",
                    n(p.detail_id),
                    n(p.tag_id),
                    n(p.kind_id)
                )
            })
            .collect(),
    );
    let notes = Note::query().order(Note::id).all().on(db).await.unwrap();
    put(
        "notes",
        notes
            .into_iter()
            .map(|x| format!("{} of={}", x.name, n(x.detail_id)))
            .collect(),
    );
    let links = Link::query().order(Link::id).all().on(db).await.unwrap();
    put(
        "links",
        links
            .into_iter()
            .map(|l| format!("{}-{}", n(l.detail_id), n(l.tag_id)))
            .collect(),
    );
    let joined = raw::query::<(i64, i64)>(
        "SELECT detail_id, kind_id FROM go_details_kinds ORDER BY detail_id, kind_id",
    )
    .all()
    .on(db)
    .await
    .unwrap();
    put(
        "details_kinds",
        joined
            .into_iter()
            .map(|(detail, kind)| format!("{detail}-{kind}"))
            .collect(),
    );
    out.join("; ")
}

fn tag(name: &str) -> impl loco_orm::write::PartialRow<Tag> + Send {
    Tag::new().set(Tag::name, name)
}

fn kind(name: &str) -> impl loco_orm::write::PartialRow<Kind> + Send {
    Kind::new().set(Kind::name, name)
}

fn note(name: &str) -> impl loco_orm::write::PartialRow<Note> + Send {
    Note::new().set(Note::name, name)
}

fn pass(note: &str) -> impl loco_orm::write::PartialRow<Pass> + Send {
    Pass::new().set(Pass::note, note)
}

fn member(name: &str) -> impl loco_orm::write::PartialRow<Member> + Send {
    Member::new().set(Member::name, name)
}

async fn stored_tag(db: &Db, name: &str) -> Tag {
    Tag::new()
        .set(Tag::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn stored_kind(db: &Db, name: &str) -> Kind {
    Kind::new()
        .set(Kind::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn stored_note(db: &Db, name: &str) -> Note {
    Note::new()
        .set(Note::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn stored_member(db: &Db, name: &str) -> Member {
    Member::new()
        .set(Member::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn stored_detail(db: &Db) -> Detail {
    Detail::new().create().on(db).await.unwrap()
}

/// One graph per `what`, saved into empty tables, and the rows it leaves. All failures are told at
/// once.
macro_rules! cases {
    ($db:ident, $($what:literal: { $($before:tt)* } $graph:expr => $rows:expr;)+) => {{
        let mut wrong = Vec::new();
        $({
            clean($db).await;
            $($before)*
            let left = match $graph.save().on($db).await {
                Ok(_) => dump($db).await,
                Err(error) => format!("{error:?}"),
            };
            if left != $rows {
                wrong.push(format!("{}\n    is   {left}\n    want {}", $what, $rows));
            }
        })+
        assert!(wrong.is_empty(), "{:?}\n{}", $db.dialect(), wrong.join("\n"));
    }};
}

fn new() -> Graph<Detail> {
    Graph::create(Detail::new())
}

const PLAIN: &str = "details: member=- billing=- shipping=- subject=-";

/// A `belongs_to` holds one record: the last one attached.
#[tokio::test]
async fn a_belongs_to_attached_twice_holds_the_last() {
    for db in &dbs("go_parent").await {
        cases! { db,
            "twice": {}
                new().belongs_to(Detail::billing, tag("a")).belongs_to(Detail::billing, tag("b"))
                => "tags: b; details: member=- billing=1 shipping=- subject=-";
            "new, then stored": { let s = stored_tag(db, "s").await; }
                new().belongs_to(Detail::billing, tag("a")).belongs_to(Detail::billing, Graph::of(&s))
                => "tags: s; details: member=- billing=1 shipping=- subject=-";
            "on a stored owner": { let d = stored_detail(db).await; }
                Graph::of(&d).belongs_to(Detail::billing, tag("a")).belongs_to(Detail::billing, tag("b"))
                => "tags: b; details: member=- billing=1 shipping=- subject=-";
            "polymorphic, another type": {}
                new().belongs_to_morph(Detail::subject, tag("a")).belongs_to_morph(Detail::subject, kind("b"))
                => "kinds: b; details: member=- billing=- shipping=- subject=Kind 1";
            "polymorphic, the same type": {}
                new().belongs_to_morph(Detail::subject, tag("a")).belongs_to_morph(Detail::subject, tag("b"))
                => "tags: b; details: member=- billing=- shipping=- subject=Tag 1";
        }
    }
}

/// One record under two relations, with either of them attached before or after.
#[tokio::test]
async fn a_parent_of_two_relations_gives_way_to_the_last() {
    for db in &dbs("go_both").await {
        cases! { db,
            "both, then the first": {}
                new().belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
                    .belongs_to(Detail::billing, tag("b"))
                => "tags: a, b; details: member=- billing=2 shipping=1 subject=-";
            "both, then the second": {}
                new().belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
                    .belongs_to(Detail::shipping, tag("b"))
                => "tags: a, b; details: member=- billing=1 shipping=2 subject=-";
            "both, then each": {}
                new().belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
                    .belongs_to(Detail::shipping, tag("b"))
                    .belongs_to(Detail::billing, tag("c"))
                => "tags: b, c; details: member=- billing=2 shipping=1 subject=-";
            "one, then both": {}
                new().belongs_to(Detail::billing, tag("b"))
                    .belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
                => "tags: a; details: member=- billing=1 shipping=1 subject=-";
            "both, twice": {}
                new().belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
                    .belongs_to_both(Detail::billing, Detail::shipping, tag("b"))
                => "tags: b; details: member=- billing=1 shipping=1 subject=-";
            "a stored record": { let s = stored_tag(db, "s").await; }
                new().belongs_to_both(Detail::billing, Detail::shipping, Graph::of(&s))
                => "tags: s; details: member=- billing=1 shipping=1 subject=-";
        }
    }
}

/// Every `has_one .. through` over one `belongs_to` shares the join record the owner points at.
#[tokio::test]
async fn through_parent_builds_one_join_record() {
    for db in &dbs("go_through_parent").await {
        cases! { db,
            "the same record twice": { let s = stored_tag(db, "s").await; }
                new().through_parent(Detail::tag, Graph::of(&s)).through_parent(Detail::tag, Graph::of(&s))
                => "tags: s; members: - tag=1 kind=-; details: member=1 billing=- shipping=- subject=-";
            "two new records": {}
                new().through_parent(Detail::tag, tag("a")).through_parent(Detail::tag, tag("b"))
                => "tags: b; members: - tag=1 kind=-; details: member=1 billing=- shipping=- subject=-";
            "two relations": {}
                new().through_parent(Detail::tag, tag("a")).through_parent(Detail::kind, kind("b"))
                => "tags: a; kinds: b; members: - tag=1 kind=1; details: member=1 billing=- shipping=- subject=-";
            "two relations, one of them twice": {}
                new().through_parent(Detail::tag, tag("a"))
                    .through_parent(Detail::kind, kind("b"))
                    .through_parent(Detail::tag, tag("c"))
                => "tags: c; kinds: b; members: - tag=1 kind=1; details: member=1 billing=- shipping=- subject=-";
            "after the join record": {}
                new().belongs_to(Detail::member, member("m")).through_parent(Detail::tag, tag("a"))
                => "tags: a; members: m tag=1 kind=-; details: member=1 billing=- shipping=- subject=-";
            "after a stored join record": { let m = stored_member(db, "m").await; }
                new().belongs_to(Detail::member, Graph::of(&m)).through_parent(Detail::tag, tag("a"))
                => "tags: a; members: m tag=1 kind=-; details: member=1 billing=- shipping=- subject=-";
            "on an owner that has a join record": {
                    let m = stored_member(db, "m").await;
                    let d = Detail::new().set(Detail::member_id, m.id).create().on(db).await.unwrap();
                }
                Graph::of(&d).through_parent(Detail::tag, tag("a")).through_parent(Detail::kind, kind("b"))
                => "tags: a; kinds: b; members: m tag=1 kind=1; details: member=1 billing=- shipping=- subject=-";
            "on a new owner that names a join record": { let m = stored_member(db, "m").await; }
                Graph::create(Detail::new().set(Detail::member_id, m.id)).through_parent(Detail::tag, tag("a"))
                => "tags: a; members: m tag=1 kind=-; details: member=1 billing=- shipping=- subject=-";
            "on a stored owner without one": { let d = stored_detail(db).await; }
                Graph::of(&d).through_parent(Detail::tag, tag("a")).through_parent(Detail::kind, kind("b"))
                => "tags: a; kinds: b; members: - tag=1 kind=1; details: member=1 billing=- shipping=- subject=-";
            // Rails also inserts the tag, which nothing points at.
            "before the join record": {}
                new().through_parent(Detail::tag, tag("a")).belongs_to(Detail::member, member("m"))
                => "members: m tag=- kind=-; details: member=1 billing=- shipping=- subject=-";
        }
    }
}

/// The same over a `has_one`: one join row, which holds every target.
#[tokio::test]
async fn through_one_builds_one_join_record() {
    for db in &dbs("go_through_one").await {
        cases! { db,
            "the same relation twice": {}
                new().through_one(Detail::pass_tag, tag("a"), Pass::new())
                    .through_one(Detail::pass_tag, tag("b"), Pass::new())
                => format!("tags: b; {PLAIN}; passes: - of=1 tag=1 kind=-");
            "two relations": {}
                new().through_one(Detail::pass_tag, tag("a"), Pass::new())
                    .through_one(Detail::pass_kind, kind("b"), Pass::new())
                => format!("tags: a; kinds: b; {PLAIN}; passes: - of=1 tag=1 kind=1");
            "after the join record": {}
                new().has_one(Detail::pass, pass("n")).through_one(Detail::pass_tag, tag("a"), Pass::new())
                => format!("tags: a; {PLAIN}; passes: n of=1 tag=1 kind=-");
            "on a stored owner without one": { let d = stored_detail(db).await; }
                Graph::of(&d).through_one(Detail::pass_tag, tag("a"), Pass::new())
                    .through_one(Detail::pass_kind, kind("b"), Pass::new())
                => format!("tags: a; kinds: b; {PLAIN}; passes: - of=1 tag=1 kind=1");
            "on an owner that has a join record": {
                    let d = stored_detail(db).await;
                    let old = stored_tag(db, "old").await;
                    Pass::new().set(Pass::note, "n").set(Pass::detail_id, d.id).set(Pass::tag_id, old.id)
                        .create().on(db).await.unwrap();
                }
                Graph::of(&d).through_one(Detail::pass_tag, tag("a"), Pass::new())
                => format!("tags: old, a; {PLAIN}; passes: n of=1 tag=2 kind=-");
            // Rails also inserts the tag, which nothing points at.
            "before the join record": {}
                new().through_one(Detail::pass_tag, tag("a"), Pass::new()).has_one(Detail::pass, pass("n"))
                => format!("{PLAIN}; passes: n of=1 tag=- kind=-");
        }
    }
}

/// `has_many`, `through`, `habtm` and their keys, in either order.
#[tokio::test]
async fn a_collection_keeps_the_order_of_its_calls() {
    for db in &dbs("go_many").await {
        cases! { db,
            "has_one twice": {}
                new().has_one(Detail::pass, pass("a")).has_one(Detail::pass, pass("b"))
                => format!("{PLAIN}; passes: b of=1 tag=- kind=-");
            "a stored child twice": { let x = stored_note(db, "a").await; }
                new().has_many(Detail::notes, Graph::of(&x)).has_many(Detail::notes, Graph::of(&x))
                => format!("{PLAIN}; notes: a of=1");
            "a record, then keys": { let x = stored_note(db, "s").await; }
                new().has_many(Detail::notes, note("n")).set_ids(Detail::notes, [x.id])
                => format!("{PLAIN}; notes: s of=1");
            "keys, then a record": { let x = stored_note(db, "s").await; }
                new().set_ids(Detail::notes, [x.id]).has_many(Detail::notes, note("n"))
                => format!("{PLAIN}; notes: s of=1, n of=1");
            "keys twice": { let x = stored_note(db, "s").await; let y = stored_note(db, "t").await; }
                new().set_ids(Detail::notes, [x.id]).set_ids(Detail::notes, [y.id])
                => format!("{PLAIN}; notes: s of=-, t of=1");
            "through: a stored record twice": { let x = stored_tag(db, "a").await; }
                new().through(Detail::linked, Graph::of(&x)).through(Detail::linked, Graph::of(&x))
                => format!("tags: a; {PLAIN}; links: 1-1, 1-1");
            "through: a record, then keys": { let x = stored_tag(db, "s").await; }
                new().through(Detail::linked, tag("n")).set_ids(Detail::linked, [x.id])
                => format!("tags: s; {PLAIN}; links: 1-1");
            "through: keys, then a record": { let x = stored_tag(db, "s").await; }
                new().set_ids(Detail::linked, [x.id]).through(Detail::linked, tag("n"))
                => format!("tags: s, n; {PLAIN}; links: 1-1, 1-2");
            "through: a join record, then a record": { let x = stored_tag(db, "s").await; }
                new().has_many(Detail::links, Link::new().set(Link::tag_id, x.id)).through(Detail::linked, tag("n"))
                => format!("tags: s, n; {PLAIN}; links: 1-1, 1-2");
            // Rails also inserts the tag, which nothing points at.
            "through: a record, then no join record": {}
                new().through(Detail::linked, tag("n")).set_ids(Detail::links, Vec::<Id<Link>>::new())
                => PLAIN;
            "habtm: a stored record twice": { let x = stored_kind(db, "a").await; }
                new().habtm(Detail::kinds, Graph::of(&x)).habtm(Detail::kinds, Graph::of(&x))
                => format!("kinds: a; {PLAIN}; details_kinds: 1-1, 1-1");
            "habtm: a record, then keys": { let x = stored_kind(db, "s").await; }
                new().habtm(Detail::kinds, kind("n")).set_ids(Detail::kinds, [x.id])
                => format!("kinds: s; {PLAIN}; details_kinds: 1-1");
            "habtm: keys, then a record": { let x = stored_kind(db, "s").await; }
                new().set_ids(Detail::kinds, [x.id]).habtm(Detail::kinds, kind("n"))
                => format!("kinds: s, n; {PLAIN}; details_kinds: 1-1, 1-2");
        }
    }
}

/// `note.mark_for_destruction` before and after a change of the same note, and next to `note_ids=`.
#[tokio::test]
async fn a_marked_record_goes_whatever_the_order() {
    for db in &dbs("go_marked").await {
        async fn owned(db: &Db) -> (Detail, Note) {
            let d = stored_detail(db).await;
            let x = d
                .assoc(Detail::notes)
                .create(Note::new().set(Note::name, "a"))
                .on(db)
                .await
                .unwrap();
            (d, x)
        }
        cases! { db,
            "a change, then the mark": { let (d, x) = owned(db).await; }
                Graph::of(&d)
                    .has_many(Detail::notes, Graph::update(x.clone().change().set(Note::name, "b")))
                    .has_many(Detail::notes, Destroy(x))
                => PLAIN;
            "the mark, then a change on one graph": { let (d, x) = owned(db).await; }
                Graph::of(&d).has_many(
                    Detail::notes,
                    Graph::update(x.change().set(Note::name, "b")).mark_for_destruction().mark_for_destruction(),
                )
                => PLAIN;
            "the mark, then the keys": { let (d, x) = owned(db).await; let id = x.id; }
                Graph::of(&d).has_many(Detail::notes, Destroy(x)).set_ids(Detail::notes, [id])
                => format!("{PLAIN}; notes: a of=1");
            "the keys, then the mark": { let d = stored_detail(db).await; let x = stored_note(db, "s").await; }
                Graph::of(&d).set_ids(Detail::notes, [x.id]).has_many(Detail::notes, Destroy(x))
                => PLAIN;
        }
        // Two values of one row, not one record: the change finds the row gone and says so.
        clean(db).await;
        let (d, x) = owned(db).await;
        let refused = Graph::of(&d)
            .has_many(Detail::notes, Destroy(x.clone()))
            .has_many(
                Detail::notes,
                Graph::update(x.change().set(Note::name, "b")),
            )
            .save()
            .on(db)
            .await;
        assert!(
            matches!(refused, Err(Error::NotFound { .. })),
            "{refused:?}"
        );
        assert_eq!(dump(db).await, format!("{PLAIN}; notes: a of=1"));
    }
}

/// What a graph says of itself before the save.
#[test]
fn a_shared_join_record_counts_once() {
    let graph = new()
        .through_parent(Detail::tag, tag("a"))
        .through_parent(Detail::kind, kind("b"));
    assert_eq!(graph.attached(Detail::member), 1);
    assert_eq!(graph.targets(Detail::member).len(), 1);
    let tags = graph.through_targets(Detail::tag);
    assert_eq!(tags[0].get(Tag::name).as_deref(), Some("a"));
    let kinds = graph.through_targets(Detail::kind);
    assert_eq!(kinds[0].get(Kind::name).as_deref(), Some("b"));

    let graph = new()
        .through_one(Detail::pass_tag, tag("a"), Pass::new())
        .through_one(Detail::pass_kind, kind("b"), Pass::new());
    assert_eq!(graph.attached(Detail::pass), 1);
    assert_eq!(graph.targets(Detail::pass).len(), 1);

    let both = new()
        .belongs_to_both(Detail::billing, Detail::shipping, tag("a"))
        .belongs_to(Detail::billing, tag("b"));
    assert_eq!(both.attached(Detail::billing), 1);
    assert_eq!(both.attached(Detail::shipping), 1);
    assert!(both.association_changed(Detail::shipping));
}

/// Every attachment that asks for the saved record gets it.
#[tokio::test]
async fn a_record_is_handed_to_each_sibling() {
    for db in &dbs("go_siblings").await {
        let (first, second) = (Sibling::new(), Sibling::new());
        new()
            .belongs_to(
                Detail::billing,
                Graph::create(tag("a"))
                    .saved_into(&first)
                    .saved_into(&second),
            )
            .belongs_to(Detail::shipping, first)
            .belongs_to_morph(Detail::subject, second)
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            dump(db).await,
            "tags: a; details: member=- billing=1 shipping=1 subject=Tag 1"
        );
    }
}

#[model(table_name = "go_labels")]
pub struct Label {
    pub id: Id<Label>,
    pub name: String,
    #[column(default)]
    pub users_count: i32,
}

#[model(table_name = "go_users", params)]
#[belongs_to(label: Label, foreign_key = label_id, required, counter_cache = users_count)]
#[belongs_to(kind: Kind, foreign_key = kind_id, required)]
pub struct User {
    pub id: Id<User>,
    pub name: Option<String>,
    pub label_id: Id<Label>,
    pub kind_id: Id<Kind>,
}

#[model(table_name = "go_boxes")]
#[belongs_to(user: User, foreign_key = user_id, autosave, validate, nested)]
#[has_one(label: Label, through = user)]
#[has_one(kind: Kind, through = user)]
#[has_many(items: Item, foreign_key = box_id, counter_cache = items_count)]
#[has_many(sized: Item, foreign_key = box_id, size(min = 1))]
pub struct Parcel {
    pub id: Id<Parcel>,
    pub user_id: Option<Id<User>>,
    #[column(default)]
    pub items_count: i32,
}

#[model(table_name = "go_items")]
#[belongs_to(owner: Parcel, foreign_key = box_id, counter_cache = items_count)]
pub struct Item {
    pub id: Id<Item>,
    pub box_id: Option<Id<Parcel>>,
}

async fn parcels(name: &str) -> Vec<Db> {
    let dbs = dbs(name).await;
    for db in &dbs {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            (
                "go_labels",
                "name TEXT NOT NULL, users_count INTEGER NOT NULL DEFAULT 0",
            ),
            (
                "go_users",
                "name TEXT, label_id BIGINT NOT NULL, kind_id BIGINT NOT NULL",
            ),
            (
                "go_boxes",
                "user_id BIGINT, items_count INTEGER NOT NULL DEFAULT 0",
            ),
            ("go_items", "box_id BIGINT"),
        ] {
            run(db, &format!("CREATE TABLE {table} ({id}, {columns})")).await;
        }
    }
    dbs
}

fn label(name: &str) -> impl loco_orm::write::PartialRow<Label> + Send {
    Label::new().set(Label::name, name)
}

fn user(json: serde_json::Value) -> UserParams {
    serde_json::from_value(json).unwrap()
}

/// The join record is one `INSERT` with both keys, so two required ones do not stand in each
/// other's way, and a missing one is told.
#[tokio::test]
async fn a_shared_join_record_has_its_required_parents() {
    required_parents().await;
}

/// The threads of a tokio runtime and of `cargo test` have 2 MiB. This repository's own tests are given more.
#[test]
fn a_graph_three_records_deep_fits_a_worker_thread() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || runtime.block_on(required_parents()))
        .unwrap()
        .join()
        .unwrap();
}

async fn required_parents() {
    for db in &parcels("go_required").await {
        let sized = || Graph::create(Parcel::new()).has_many(Parcel::sized, Item::new());
        let saved = sized()
            .through_parent(Parcel::label, label("a"))
            .through_parent(Parcel::kind, kind("b"))
            .save()
            .on(db)
            .await
            .unwrap();
        let users = User::query().all().on(db).await.unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(saved.user_id, Some(users[0].id));
        let labels = Label::query().all().on(db).await.unwrap();
        assert_eq!((labels.len(), labels[0].users_count), (1, 1));

        let refused = sized()
            .through_parent(Parcel::label, label("c"))
            .save()
            .on(db)
            .await;
        let Err(Error::Validation(errors)) = refused else {
            panic!("{refused:?}");
        };
        let names: Vec<String> = errors.iter().map(|e| format!("{e:?}")).collect();
        assert_eq!(names, [r#"("user.kind", "must exist")"#]);
        assert_eq!(Label::query().count().on(db).await.unwrap(), 1);

        // nested attributes of the join record, before and after
        let nested = sized()
            .nested(Parcel::user, user(serde_json::json!({"name": "u"})))
            .through_parent(Parcel::label, label("d"))
            .through_parent(Parcel::kind, kind("e"))
            .save()
            .on(db)
            .await
            .unwrap();
        let after = sized()
            .through_parent(Parcel::label, label("f"))
            .through_parent(Parcel::kind, kind("g"))
            .nested(Parcel::user, user(serde_json::json!({"name": "u"})))
            .save()
            .on(db)
            .await
            .unwrap();
        for (owner, label, kind) in [(nested, "d", "e"), (after, "f", "g")] {
            let user = User::find(owner.user_id.unwrap()).on(db).await.unwrap();
            assert_eq!(user.name.as_deref(), Some("u"));
            let now = Label::find(user.label_id).on(db).await.unwrap();
            assert_eq!((now.name.as_str(), now.users_count), (label, 1));
            assert_eq!(Kind::find(user.kind_id).on(db).await.unwrap().name, kind);
        }
        assert_eq!(User::query().count().on(db).await.unwrap(), 3);

        // attributes of the stored one, and a new target
        Graph::of(&saved)
            .nested(
                Parcel::user,
                user(serde_json::json!({"id": users[0].id, "name": "v"})),
            )
            .through_parent(Parcel::label, label("h"))
            .save()
            .on(db)
            .await
            .unwrap();
        let now = User::find(users[0].id).on(db).await.unwrap();
        assert_eq!(now.name.as_deref(), Some("v"));
        assert_eq!(now.kind_id, users[0].kind_id);
        let named = Label::find(now.label_id).on(db).await.unwrap();
        assert_eq!((named.name.as_str(), named.users_count), ("h", 1));
        let old = Label::find(users[0].label_id).on(db).await.unwrap();
        assert_eq!(old.users_count, 0);
        assert_eq!(User::query().count().on(db).await.unwrap(), 3);
    }
}

/// A stored child attached twice joins once, and keys count for `size(..)`.
#[tokio::test]
async fn the_count_of_an_owner_follows_the_rows() {
    for db in &parcels("go_counts").await {
        let item = Item::new().create().on(db).await.unwrap();
        for twice in [true, false] {
            let item = item.reload().on(db).await.unwrap();
            let owner = if twice {
                Graph::create(Parcel::new()).has_many(Parcel::sized, Item::new())
            } else {
                let stored = Graph::create(Parcel::new())
                    .has_many(Parcel::sized, Item::new())
                    .save()
                    .on(db)
                    .await
                    .unwrap();
                Graph::of(&stored).has_many(Parcel::sized, Item::new())
            };
            let saved = owner
                .has_many(Parcel::items, Graph::of(&item))
                .has_many(Parcel::items, Graph::of(&item))
                .save()
                .on(db)
                .await
                .unwrap();
            let rows = saved.related(Parcel::items).count().on(db).await.unwrap();
            let stored = saved.reload().on(db).await.unwrap().items_count;
            assert_eq!(
                (i64::from(stored), i64::from(saved.items_count)),
                (rows, rows)
            );
        }

        let item = Item::new().create().on(db).await.unwrap();
        let saved = Graph::create(Parcel::new())
            .set_ids(Parcel::sized, [item.id])
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            saved.related(Parcel::sized).count().on(db).await.unwrap(),
            1
        );
    }
}

#[model(table_name = "go_details")]
#[has_many(links: Link, foreign_key = detail_id)]
#[has_many(linked: Tag, through = links, source = tag, size(min = 1, max = 2))]
pub struct Reached {
    pub id: Id<Reached>,
}

#[model(table_name = "go_details")]
#[has_and_belongs_to_many(kinds: Kind, join_table = "go_details_kinds", foreign_key = "detail_id", size(min = 1, max = 2))]
pub struct Paired {
    pub id: Id<Paired>,
}

#[model(table_name = "go_details")]
#[has_many(notes: Note, foreign_key = detail_id, autosave, size(min = 1, max = 2))]
pub struct Noted {
    pub id: Id<Noted>,
}

/// `validates :linked, length: { in: 1..2 }` counts what the owner will hold, whichever call
/// attached it.
#[tokio::test]
async fn a_size_counts_every_kind_of_attachment() {
    /// "" when the save passes, else the failure.
    macro_rules! told {
        ($db:ident, $graph:expr) => {
            match $graph.save().on($db).await {
                Ok(_) => "",
                Err(Error::Validation(errors)) => {
                    match errors.iter().next().map(|(_, message)| message.to_owned()) {
                        Some(m) if m.contains("too short") => "short",
                        Some(m) if m.contains("too long") => "long",
                        other => panic!("{other:?}"),
                    }
                }
                Err(other) => panic!("{other:?}"),
            }
        };
    }
    for db in &dbs("go_sizes").await {
        let x = stored_tag(db, "x").await;
        let made = || Graph::create(Reached::new());
        assert_eq!(told!(db, made()), "short");
        assert_eq!(told!(db, made().through(Reached::linked, tag("a"))), "");
        assert_eq!(told!(db, made().set_ids(Reached::linked, [x.id])), "");
        let none = Vec::<Id<Tag>>::new;
        assert_eq!(told!(db, made().set_ids(Reached::linked, none())), "short");
        let owner = made()
            .through(Reached::linked, Graph::of(&x))
            .save()
            .on(db)
            .await
            .unwrap();
        let of = || Graph::of(&owner);
        // the one it has, again
        assert_eq!(
            told!(
                db,
                of().through(Reached::linked, Graph::of(&x))
                    .through(Reached::linked, tag("b"))
            ),
            ""
        );
        assert_eq!(told!(db, of().through(Reached::linked, tag("c"))), "long");
        assert_eq!(told!(db, of().set_ids(Reached::linked, none())), "short");
        assert_eq!(told!(db, of().set_ids(Reached::linked, [x.id])), "");
        assert_eq!(
            told!(db, of().through(Reached::linked, Destroy(x.clone()))),
            "short"
        );

        let k = stored_kind(db, "k").await;
        let made = || Graph::create(Paired::new());
        assert_eq!(told!(db, made()), "short");
        assert_eq!(told!(db, made().set_ids(Paired::kinds, [k.id])), "");
        let owner = made()
            .habtm(Paired::kinds, Graph::of(&k))
            .save()
            .on(db)
            .await
            .unwrap();
        let of = || Graph::of(&owner);
        assert_eq!(
            told!(
                db,
                of().habtm(Paired::kinds, Graph::of(&k))
                    .habtm(Paired::kinds, kind("b"))
            ),
            ""
        );
        assert_eq!(told!(db, of().habtm(Paired::kinds, kind("c"))), "long");

        // a stored record that joins is one more, and the same one twice is one
        let owner = Graph::create(Noted::new())
            .has_many(Noted::notes, note("a"))
            .save()
            .on(db)
            .await
            .unwrap();
        let of = || Graph::of(&owner);
        let free = [stored_note(db, "b").await, stored_note(db, "c").await];
        assert_eq!(
            told!(
                db,
                of().has_many(Noted::notes, Graph::of(&free[0]))
                    .has_many(Noted::notes, Graph::of(&free[1]))
            ),
            "long"
        );
        assert_eq!(
            told!(
                db,
                of().has_many(Noted::notes, Graph::of(&free[0]))
                    .has_many(Noted::notes, Graph::of(&free[0]))
            ),
            ""
        );
        assert_eq!(owner.related(Noted::notes).count().on(db).await.unwrap(), 2);
    }
}
