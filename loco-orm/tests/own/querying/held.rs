//! What a `has_one` and a scoped `has_many` take out: the record the `has_one` holds, the rows
//! the `has_many`'s scope reaches, and no others. The expected rows are those Rails 8.1 leaves.
use super::*;

#[model(table_name = "own_held_clubs")]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

#[model(table_name = "own_held_accts")]
#[belongs_to(club: Club, optional)]
#[belongs_to(firm: Firm, optional)]
pub struct Acct {
    pub id: Id<Acct>,
    pub name: String,
    pub club_id: Option<Id<Club>>,
    pub firm_id: Option<Id<Firm>>,
}

#[model(table_name = "own_held_firms")]
#[has_one(acct: Acct, foreign_key = firm_id)]
#[has_one(last_acct: Acct, foreign_key = firm_id, scope = |q| q.order(Acct::id.desc()))]
#[has_one(gone_acct: Acct, foreign_key = firm_id, dependent = delete)]
#[has_one(named_acct: Acct, foreign_key = firm_id, scope_with = |q, f| q.filter(Acct::name.eq(f.name.clone())))]
#[has_many(accts: Acct, foreign_key = firm_id)]
#[has_many(first_acct: Acct, foreign_key = firm_id, scope = |q| q.order(Acct::id.asc()).limit(1))]
#[has_many(first_gone: Acct, foreign_key = firm_id, dependent = delete_all, scope = |q| q.order(Acct::id.asc()).limit(1))]
#[has_many(named: Acct, foreign_key = firm_id, scope_with = |q, f| q.filter(Acct::name.eq(f.name.clone())))]
#[has_many(clubbed: Acct, foreign_key = firm_id, scope = |q| q.joins(Acct::club).filter(Club::name.eq("c1")))]
#[has_many(clubbed_gone: Acct, foreign_key = firm_id, dependent = delete_all, scope = |q| q.joins(Acct::club).filter(Club::name.eq("c1")))]
#[has_many(texted: Acct, foreign_key = firm_id, scope = |q| q.joins_sql("INNER JOIN own_held_clubs ON own_held_clubs.id = own_held_accts.club_id"))]
#[has_many(texted_gone: Acct, foreign_key = firm_id, dependent = delete_all, scope = |q| q.joins_sql("INNER JOIN own_held_clubs ON own_held_clubs.id = own_held_accts.club_id"))]
#[has_many(once: Acct, foreign_key = firm_id, scope = |q| q.distinct())]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

/// A firm named `a` with accounts 1 `a` of club 1, 2 `b` of club 2, 3 `a` of club 3 and 4 `b` of
/// no club; account 5 is nobody's.
async fn firms(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE own_held_clubs (id {key}, name text NOT NULL)"),
            format!("CREATE TABLE own_held_firms (id {key}, name text NOT NULL)"),
            format!(
                "CREATE TABLE own_held_accts (id {key}, name text NOT NULL, club_id bigint, \
                 firm_id bigint)"
            ),
            "INSERT INTO own_held_clubs VALUES (1, 'c1'), (2, 'c2'), (3, 'c3')".to_owned(),
            "INSERT INTO own_held_firms VALUES (1, 'a')".to_owned(),
            "INSERT INTO own_held_accts (name, club_id, firm_id) VALUES ('a', 1, 1), \
             ('b', 2, 1), ('a', 3, 1), ('b', NULL, 1), ('z', NULL, NULL)"
                .to_owned(),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

/// The accounts, `-3` for one that has no firm.
async fn left(db: &Db) -> Vec<i64> {
    let rows = raw::query::<(i64,)>(
        "SELECT CASE WHEN firm_id IS NULL THEN -id ELSE id END FROM own_held_accts ORDER BY own_held_accts.id",
    );
    let rows = rows.all().on(db).await.unwrap();
    rows.into_iter().map(|(key,)| key).collect()
}

/// Run `$body` on fresh rows, on each database: what it answers, and the accounts it leaves.
macro_rules! check {
    ($name:literal, $answer:expr, $left:expr, |$f:ident, $db:ident| $body:expr) => {
        for $db in firms(concat!("own_held_", $name)).await {
            let $f = Firm::find(1).on(&$db).await.unwrap();
            let answer = $body.on(&$db).await.unwrap();
            let on = $db.dialect();
            assert_eq!(answer, $answer, "{on:?}: {}", stringify!($body));
            assert_eq!(left(&$db).await, $left, "{on:?}: {}", stringify!($body));
        }
    };
}

async fn acct(db: &Db, key: i64) -> Acct {
    Acct::find(key).on(db).await.unwrap()
}

#[tokio::test]
async fn a_has_one_lets_go_of_the_record_it_holds_only() {
    check!("oc1", true, [-1, 2, 3, 4, -5], |f, db| f
        .assoc(Firm::acct)
        .clear());
    check!("oc2", true, [1, 2, 3, -4, -5], |f, db| f
        .assoc(Firm::last_acct)
        .clear());
    check!("oc3", true, [2, 3, 4, -5], |f, db| f
        .assoc(Firm::gone_acct)
        .clear());
    check!("oc4", true, [-1, 2, 3, 4, -5], |f, db| f
        .assoc(Firm::named_acct)
        .clear());
}

#[tokio::test]
async fn assigning_a_has_one_replaces_the_record_it_holds_only() {
    for (name, own, desc) in [
        ("own_held_os1", 5, false),
        ("own_held_os2", 2, false),
        ("own_held_os3", 5, true),
    ] {
        for db in firms(name).await {
            let f = Firm::find(1).on(&db).await.unwrap();
            let target = acct(&db, own).await;
            let (stored, want) = if desc {
                let set = f.assoc(Firm::last_acct).set(&target).on(&db).await;
                (set.unwrap(), [1, 2, 3, -4, 5])
            } else {
                let set = f.assoc(Firm::acct).set(&target).on(&db).await;
                (set.unwrap(), [-1, 2, 3, 4, if own == 5 { 5 } else { -5 }])
            };
            assert_eq!(stored.id, target.id);
            assert_eq!(left(&db).await, want, "{:?}: {name}", db.dialect());
        }
    }
}

#[tokio::test]
async fn a_new_has_one_replaces_the_record_it_holds_only() {
    for db in firms("own_held_on1").await {
        let f = Firm::find(1).on(&db).await.unwrap();
        let new = Acct::new().set(Acct::name, "n");
        f.assoc(Firm::acct).create(new).on(&db).await.unwrap();
        assert_eq!(left(&db).await, [-1, 2, 3, 4, -5, 6], "create");
        // The new row is the one this scope's order holds: nothing leaves.
        let new = Acct::new().set(Acct::name, "n");
        f.assoc(Firm::last_acct).create(new).on(&db).await.unwrap();
        assert_eq!(left(&db).await, [-1, 2, 3, 4, -5, 6, 7], "create, ordered");
        let new = Acct::new().set(Acct::name, "n");
        f.assoc(Firm::acct).set_new(new).on(&db).await.unwrap();
        assert_eq!(left(&db).await, [-1, -2, 3, 4, -5, 6, 7, 8], "set_new");
        let new = Acct::new().set(Acct::name, "n");
        let _built = f
            .assoc(Firm::acct)
            .build_replacing(new)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(left(&db).await, [-1, -2, -3, 4, -5, 6, 7, 8], "build");
    }
}

#[tokio::test]
async fn clear_takes_out_what_a_scoped_has_many_reaches() {
    check!("mc1", 4, [-1, -2, -3, -4, -5], |f, db| f
        .assoc(Firm::accts)
        .clear());
    check!("mc2", 1, [-1, 2, 3, 4, -5], |f, db| f
        .assoc(Firm::first_acct)
        .clear());
    check!("mc3", 1, [2, 3, 4, -5], |f, db| f
        .assoc(Firm::first_gone)
        .clear());
    check!("mc4", 2, [-1, 2, -3, 4, -5], |f, db| f
        .assoc(Firm::named)
        .clear());
    check!("mc5", 1, [-1, 2, 3, 4, -5], |f, db| f
        .assoc(Firm::clubbed)
        .clear());
    check!("mc6", 1, [2, 3, 4, -5], |f, db| f
        .assoc(Firm::clubbed_gone)
        .clear());
    check!("mc7", 3, [-1, -2, -3, 4, -5], |f, db| f
        .assoc(Firm::texted)
        .clear());
    check!("mc8", 3, [4, -5], |f, db| f
        .assoc(Firm::texted_gone)
        .clear());
    check!("mc9", 4, [-1, -2, -3, -4, -5], |f, db| f
        .assoc(Firm::once)
        .clear());
}

#[tokio::test]
async fn delete_all_takes_out_what_a_scoped_has_many_reaches() {
    use loco_orm::Dependent::{DeleteAll, Nullify};
    check!("md1", 1, [2, 3, 4, -5], |f, db| f
        .assoc(Firm::first_acct)
        .delete_all(DeleteAll));
    check!("md2", 1, [-1, 2, 3, 4, -5], |f, db| f
        .assoc(Firm::first_acct)
        .delete_all(Nullify));
    check!("md3", 2, [2, 4, -5], |f, db| f
        .assoc(Firm::named)
        .delete_all(DeleteAll));
    check!("md4", 1, [2, 3, 4, -5], |f, db| f
        .assoc(Firm::clubbed)
        .delete_all(DeleteAll));
    check!("md5", 3, [4, -5], |f, db| f
        .assoc(Firm::texted)
        .delete_all(DeleteAll));
    check!("md6", 3, [-1, -2, -3, 4, -5], |f, db| f
        .assoc(Firm::texted)
        .delete_all(Nullify));
}

#[tokio::test]
async fn replace_takes_out_what_a_scoped_has_many_reaches() {
    for db in firms("own_held_mr1").await {
        let f = Firm::find(1).on(&db).await.unwrap();
        let two = [acct(&db, 2).await];
        f.assoc(Firm::named).replace(&two).on(&db).await.unwrap();
        assert_eq!(left(&db).await, [-1, 2, -3, 4, -5]);
        let four = [acct(&db, 4).await];
        let limited = f.assoc(Firm::first_acct);
        let now = limited.replace(&four).on(&db).await.unwrap();
        assert_eq!(now[0].id, Id::from(4));
        assert_eq!(left(&db).await, [-1, -2, -3, 4, -5]);
    }
}

#[tokio::test]
async fn delete_leaves_a_record_outside_the_scope() {
    for db in firms("own_held_mx1").await {
        let f = Firm::find(1).on(&db).await.unwrap();
        let (two, five) = (acct(&db, 2).await, acct(&db, 5).await);
        for gone in [
            f.assoc(Firm::named).delete(&two).on(&db).await,
            f.assoc(Firm::clubbed).delete(&two).on(&db).await,
            f.assoc(Firm::accts).delete(&five).on(&db).await,
        ] {
            assert_eq!(gone.unwrap(), 0);
        }
        assert_eq!(left(&db).await, [1, 2, 3, 4, -5]);
        // A limit says how many, not which: the record is found through the scope.
        let gone = f.assoc(Firm::first_acct).delete(&two).on(&db).await;
        assert_eq!(gone.unwrap(), 1);
        assert_eq!(left(&db).await, [1, -2, 3, 4, -5]);
    }
}

/// Delete a firm whose one association is `$relation`: the accounts that are left.
macro_rules! deleted {
    ($module:ident, $left:expr, #[$($relation:tt)+]) => {
        mod $module {
            use super::*;
            #[model(table_name = "own_held_accts")]
            #[belongs_to(club: Club, optional)]
            #[belongs_to(firm: Firm, optional)]
            pub struct Acct {
                pub id: Id<Acct>,
                pub name: String,
                pub club_id: Option<Id<Club>>,
                pub firm_id: Option<Id<Firm>>,
            }
            #[model(table_name = "own_held_firms")]
            #[$($relation)+]
            pub struct Firm {
                pub id: Id<Firm>,
                pub name: String,
            }
        }
        for db in firms(concat!("own_held_", stringify!($module))).await {
            let firm = $module::Firm::find(1).on(&db).await.unwrap();
            firm.destroy().on(&db).await.unwrap();
            assert_eq!(left(&db).await, $left, "{:?}: {}", db.dialect(), stringify!($module));
        }
    };
}

#[tokio::test]
async fn an_owner_s_delete_takes_a_has_one_s_record_only() {
    deleted!(da, [2, 3, 4, -5], #[has_one(x: Acct, dependent = delete)]);
    deleted!(db_, [1, 2, 3, -5], #[has_one(x: Acct, dependent = delete, scope = |q| q.order(Acct::id.desc()))]);
    deleted!(dc, [2, 3, 4, -5], #[has_one(x: Acct, dependent = delete_all)]);
    deleted!(dd, [-1, 2, 3, 4, -5], #[has_one(x: Acct, dependent = nullify)]);
    deleted!(de, [1, 2, 3, -4, -5], #[has_one(x: Acct, dependent = nullify, scope = |q| q.order(Acct::id.desc()))]);
}

#[tokio::test]
async fn an_owner_s_delete_takes_what_a_scoped_has_many_reaches() {
    deleted!(ma, [2, 3, 4, -5], #[has_many(x: Acct, dependent = delete, scope = |q| q.order(Acct::id.asc()).limit(1))]);
    deleted!(mb, [2, 3, 4, -5], #[has_many(x: Acct, dependent = delete_all, scope = |q| q.order(Acct::id.asc()).limit(1))]);
    deleted!(mc, [-1, 2, 3, 4, -5], #[has_many(x: Acct, dependent = nullify, scope = |q| q.order(Acct::id.asc()).limit(1))]);
    deleted!(md, [2, 4, -5], #[has_many(x: Acct, dependent = delete_all, scope_with = |q, f| q.filter(Acct::name.eq(f.name.clone())))]);
    deleted!(me, [2, 3, 4, -5], #[has_many(x: Acct, dependent = delete_all, scope = |q| q.joins(Acct::club).filter(Club::name.eq("c1")))]);
    deleted!(mf, [4, -5], #[has_many(x: Acct, dependent = delete_all, scope = |q| q.joins_sql("INNER JOIN own_held_clubs ON own_held_clubs.id = own_held_accts.club_id"))]);
    deleted!(mg, [-1, -2, -3, 4, -5], #[has_many(x: Acct, dependent = nullify, scope = |q| q.joins_sql("INNER JOIN own_held_clubs ON own_held_clubs.id = own_held_accts.club_id"))]);
}

#[model(table_name = "own_held_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub name: String,
    #[polymorphic(Page, Card)]
    pub subject: NoteSubject,
}

#[model(table_name = "own_held_pages")]
#[has_many(tasks: Note, as = subject, scope = |q| q.filter(Note::name.eq("task")))]
#[has_many(gone_tasks: Note, as = subject, dependent = delete_all, scope = |q| q.filter(Note::name.eq("task")))]
#[has_one(note: Note, as = subject, dependent = delete)]
pub struct Page {
    pub id: Id<Page>,
}

#[model(table_name = "own_held_cards")]
pub struct Card {
    pub id: Id<Card>,
}

/// Page 1 has notes 1 `task`, 2 `memo` and 3 `task`; card 1 has 4 and page 2 has 5, both `task`.
#[tokio::test]
async fn a_polymorphic_association_takes_out_its_own_rows_only() {
    use loco_orm::Dependent::DeleteAll;
    for step in ["clear", "delete_all", "replace", "set none", "destroy"] {
        let name = format!("own_held_p_{}", step.replace(' ', "_"));
        for options in targets(&name).await {
            let db = Db::connect_with(options).await.unwrap();
            for sql in [
                "CREATE TABLE own_held_pages (id bigint PRIMARY KEY)",
                "CREATE TABLE own_held_cards (id bigint PRIMARY KEY)",
                "CREATE TABLE own_held_notes (id bigint PRIMARY KEY, name text NOT NULL, \
                 subject_type text NOT NULL, subject_id bigint NOT NULL)",
                "INSERT INTO own_held_pages VALUES (1), (2)",
                "INSERT INTO own_held_cards VALUES (1)",
                "INSERT INTO own_held_notes VALUES (1, 'task', 'Page', 1), (2, 'memo', 'Page', 1), \
                 (3, 'task', 'Page', 1), (4, 'task', 'Card', 1), (5, 'task', 'Page', 2)",
            ] {
                run(&db, sql).await;
            }
            let page = Page::find(1).on(&db).await.unwrap();
            let want: &[i64] = match step {
                "clear" => {
                    let gone = page.assoc(Page::gone_tasks).clear().on(&db).await;
                    assert_eq!(gone.unwrap(), 2);
                    &[2, 4, 5]
                }
                "delete_all" => {
                    let gone = page.assoc(Page::tasks).delete_all(DeleteAll).on(&db).await;
                    assert_eq!(gone.unwrap(), 2);
                    &[2, 4, 5]
                }
                "replace" => {
                    let one = [Note::find(1).on(&db).await.unwrap()];
                    let tasks = page.assoc(Page::gone_tasks);
                    tasks.replace(&one).on(&db).await.unwrap();
                    &[1, 2, 4, 5]
                }
                "set none" => {
                    page.assoc(Page::note).clear().on(&db).await.unwrap();
                    &[2, 3, 4, 5]
                }
                _ => {
                    page.destroy().on(&db).await.unwrap();
                    // The tasks, then the first note that is left.
                    &[4, 5]
                }
            };
            let left = raw::query::<(i64,)>("SELECT id FROM own_held_notes ORDER BY id");
            let left = left.all().on(&db).await.unwrap();
            let left: Vec<i64> = left.into_iter().map(|(key,)| key).collect();
            assert_eq!(left, want, "{:?}: {step}", db.dialect());
        }
    }
}
