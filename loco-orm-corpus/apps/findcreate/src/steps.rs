//! Findcreate steps FC01..FC16 (D1893): find_or_create_by, create_or_find_by, find_or_initialize_by,
//! first_or_create / first_or_initialize, exists? / any? / none? / one? / many?, sole.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Note, Tag, User};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("FC01", |db| Box::pin(f01(db))),
    ("FC02", |db| Box::pin(f02(db))),
    ("FC03", |db| Box::pin(f03(db))),
    ("FC04", |db| Box::pin(f04(db))),
    ("FC05", |db| Box::pin(f05(db))),
    ("FC06", |db| Box::pin(f06(db))),
    ("FC07", |db| Box::pin(f07(db))),
    ("FC08", |db| Box::pin(f08(db))),
    ("FC09", |db| Box::pin(f09(db))),
    ("FC10", |db| Box::pin(f10(db))),
    ("FC11", |db| Box::pin(f11(db))),
    ("FC12", |db| Box::pin(f12(db))),
    ("FC13", |db| Box::pin(f13(db))),
    ("FC14", |db| Box::pin(f14(db))),
    ("FC15", |db| Box::pin(f15(db))),
    ("FC16", |db| Box::pin(f16(db))),
];

static VERBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

/// The value of `f` and the verbs of the statements it sent (SELECT, INSERT, UPDATE, DELETE), in order.
async fn logged<T>(db: &Db, f: impl Future<Output = T>) -> (T, Vec<String>) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            let verb = event
                .sql()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_uppercase();
            if matches!(verb.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE") {
                VERBS.lock().unwrap().push(verb);
            }
        });
    });
    VERBS.lock().unwrap().clear();
    let value = f.await;
    let verbs = std::mem::take(&mut *VERBS.lock().unwrap());
    (value, verbs)
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn user(u: &User, created: bool) -> Value {
    json!([
        u.id.into_inner(),
        u.email,
        u.name,
        u.role,
        u.age,
        u.logins,
        true,
        created,
        ts(&u.created_at)
    ])
}

fn tag(t: &Tag, created: bool) -> Value {
    json!([t.id.into_inner(), t.name, t.kind, true, created])
}

fn errors(e: &Error) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(v) = e.validation() {
        for (field, kind, _) in v.details() {
            let name = format!("{kind:?}").to_lowercase();
            out.entry(field.to_string())
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .unwrap()
                .push(json!(name));
        }
    }
    Value::Object(out)
}

/// The class of an error and what it names.
fn raised(e: &Error) -> Value {
    match e {
        Error::NotFound { model, .. } => json!(["RecordNotFound", model]),
        Error::MultipleRows { model } => json!(["SoleRecordExceeded", model]),
        e if e.validation().is_some() => json!(["RecordInvalid", errors(e)]),
        e if e.is_unique_violation() => json!(["RecordNotUnique"]),
        e => json!(["other", e.to_string()]),
    }
}

async fn counts(db: &Db) -> Value {
    json!([
        User::query().count(db).await.unwrap(),
        Tag::query().count(db).await.unwrap(),
        Note::query().count(db).await.unwrap()
    ])
}

fn pair(v: Value, verbs: Vec<String>) -> Value {
    json!([v, verbs])
}

async fn foc(db: &Db, email: &str, name: &str, role: &str) -> Value {
    let (r, verbs) = logged(
        db,
        User::query().find_or_create_by(
            User::email.eq(email),
            User::new().set(User::name, name).set(User::role, role),
            db,
        ),
    )
    .await;
    let (u, created) = r.unwrap();
    pair(user(&u, created), verbs)
}

/// findcreate.01 find_or_create_by with a block.
async fn f01(db: &Db) -> Value {
    let found = foc(db, "ada@x.io", "Dup", "x").await;
    let made = foc(db, "new@x.io", "New", "member").await;
    let again = foc(db, "new@x.io", "Other", "x").await;
    json!({"found": found, "made": made, "again": again, "counts": counts(db).await})
}

/// findcreate.02 several attributes, nil, a default column.
async fn f02(db: &Db) -> Value {
    let (two, v) = logged(
        db,
        User::query().find_or_create_by(
            User::name.eq("Bo") & User::role.eq("member"),
            User::new().set(User::email, "unused@x.io"),
            db,
        ),
    )
    .await;
    let (u, c) = two.unwrap();
    let two = pair(user(&u, c), v);
    let (none, v) = logged(
        db,
        User::query().find_or_create_by(
            User::name.eq("Zed") & User::role.eq("guest"),
            User::new().set(User::email, "zed@x.io"),
            db,
        ),
    )
    .await;
    let (u, c) = none.unwrap();
    let none = pair(user(&u, c), v);
    let (r, v) = logged(
        db,
        User::query().find_or_create_by(
            User::name.eq("Cy") & User::age.is_null(),
            User::new()
                .set(User::email, "unused@x.io")
                .set(User::role, "x"),
            db,
        ),
    )
    .await;
    let (u, c) = r.unwrap();
    let nil_found = pair(user(&u, c), v);
    let (r, v) = logged(
        db,
        User::query().find_or_create_by(
            User::name.eq("Nil") & User::age.is_null(),
            User::new()
                .set(User::email, "nil@x.io")
                .set(User::role, "guest"),
            db,
        ),
    )
    .await;
    let (u, c) = r.unwrap();
    let nil_made = pair(user(&u, c), v);
    let (r, v) = logged(
        db,
        User::query().find_or_create_by(
            User::email.eq("lg@x.io") & User::logins.eq(7),
            User::new().set(User::name, "Lg").set(User::role, "member"),
            db,
        ),
    )
    .await;
    let (u, c) = r.unwrap();
    let logins = pair(user(&u, c), v);
    json!({"two": two, "none": none, "nil_found": nil_found, "nil_made": nil_made, "logins": logins, "counts": counts(db).await})
}

async fn tag_foc(db: &Db, name: &str, kind: Option<&str>) -> (Result<(Tag, bool)>, Vec<String>) {
    let new = match kind {
        Some(k) => Tag::new().set(Tag::kind, k),
        None => Tag::new(),
    };
    logged(
        db,
        Tag::query().find_or_create_by(Tag::name.eq(name), new, db),
    )
    .await
}

/// findcreate.03 find_or_create_by! and the invalid record find_or_create_by returns.
async fn f03(db: &Db) -> Value {
    let (r, v) = tag_foc(db, "go", None).await;
    let (t, c) = r.unwrap();
    let fine = pair(tag(&t, c), v);
    let (r, v) = tag_foc(db, "rust", None).await;
    let (t, c) = r.unwrap();
    let existing = pair(tag(&t, c), v);
    let (r, v) = tag_foc(db, "", None).await;
    let blank_bang = pair(raised(&r.as_ref().err().cloned().unwrap()), v.clone());
    let blank = json!([[null, "", null, false, false], errors(&r.err().unwrap()), v]);
    let (r, v) = tag_foc(db, "zig", Some("lang")).await;
    let (t, c) = r.unwrap();
    let with_kind = pair(tag(&t, c), v);
    json!({"fine": fine, "existing": existing, "blank_bang": blank_bang, "blank": blank, "with_kind": with_kind, "counts": counts(db).await})
}

async fn cof(db: &Db, email: &str, name: &str, role: &str) -> Value {
    let (r, verbs) = logged(
        db,
        User::query().create_or_find_by(
            User::email.eq(email),
            User::new().set(User::name, name).set(User::role, role),
            db,
        ),
    )
    .await;
    let (u, created) = r.unwrap();
    pair(user(&u, created), verbs)
}

/// findcreate.04 create_or_find_by: a new row, an existing one (the INSERT fails and the row is read back).
async fn f04(db: &Db) -> Value {
    let fresh = cof(db, "fresh@x.io", "Fresh", "member").await;
    let existing = cof(db, "bo@x.io", "Dup", "x").await;
    let again = cof(db, "fresh@x.io", "Dup", "x").await;
    json!({"fresh": fresh, "existing": existing, "again": again, "counts": counts(db).await})
}

/// findcreate.05 the read back uses every attribute.
async fn f05(db: &Db) -> Value {
    let (r, v) = logged(
        db,
        User::query().create_or_find_by(
            User::email.eq("ed@x.io") & User::name.eq("Dup"),
            User::new().set(User::role, "x"),
            db,
        ),
    )
    .await;
    let mismatch = pair(raised(&r.err().unwrap()), v);
    let (r, v) = logged(
        db,
        User::query().create_or_find_by(
            User::email.eq("ed@x.io") & User::name.eq("Ed"),
            User::new().set(User::role, "x"),
            db,
        ),
    )
    .await;
    let (u, c) = r.unwrap();
    let matched = pair(user(&u, c), v);
    let (r, v) = logged(
        db,
        User::query().create_or_find_by(
            User::email.eq("ed@x.io") & User::name.eq("Nope"),
            User::new().set(User::role, "x"),
            db,
        ),
    )
    .await;
    let bang = pair(raised(&r.err().unwrap()), v);
    json!({"mismatch": mismatch, "match": matched, "bang": bang, "counts": counts(db).await})
}

/// findcreate.06 create_or_find_by over a model with a uniqueness validation.
async fn f06(db: &Db) -> Value {
    let one = |name: &'static str| async move {
        logged(
            db,
            Tag::query().create_or_find_by(Tag::name.eq(name), Tag::new(), db),
        )
        .await
    };
    // Rails: the validation answers before the INSERT, `create` returns the invalid record, and
    // `create_or_find_by` hands it back unsaved; the bang form raises `RecordInvalid`.
    let shape = |name: &str, r: Result<(Tag, bool)>, v: Vec<String>| match r {
        Ok((t, c)) => pair(tag(&t, c), v),
        Err(e) => json!([[null, name, null, false, false], errors(&e), v]),
    };
    let (r, v) = one("rust").await;
    let existing = shape("rust", r, v);
    let (r, v) = one("ruby").await;
    let existing_bang = match r {
        Ok((t, c)) => pair(tag(&t, c), v),
        Err(e) => pair(raised(&e), v),
    };
    let (r, v) = one("elixir").await;
    let fresh = shape("elixir", r, v);
    let (r, v) = one("").await;
    let blank = shape("", r, v);
    json!({"existing": existing, "existing_bang": existing_bang, "fresh": fresh, "blank": blank, "counts": counts(db).await})
}

/// findcreate.07 the INSERT-first path inside a transaction.
async fn f07(db: &Db) -> Value {
    let (r, v) = logged(
        db,
        db.transaction(async |tx| {
            let (a, ac) = User::query()
                .create_or_find_by(
                    User::email.eq("cy@x.io"),
                    User::new().set(User::name, "Dup").set(User::role, "x"),
                    tx,
                )
                .await?;
            let b = User::new()
                .set(User::email, "tx@x.io")
                .set(User::name, "Tx")
                .set(User::role, "member")
                .create(tx)
                .await?;
            let (c, cc) = User::query()
                .create_or_find_by(
                    User::email.eq("tx@x.io"),
                    User::new().set(User::name, "Dup").set(User::role, "x"),
                    tx,
                )
                .await?;
            Ok::<_, Error>(json!([user(&a, ac), user(&b, true), user(&c, cc)]))
        }),
    )
    .await;
    let inside = pair(r.unwrap(), v);
    let (_, v) = logged(
        db,
        db.transaction(async |tx| {
            User::query()
                .create_or_find_by(
                    User::email.eq("rb@x.io"),
                    User::new().set(User::name, "Rb").set(User::role, "member"),
                    tx,
                )
                .await?;
            User::query()
                .create_or_find_by(
                    User::email.eq("di@x.io"),
                    User::new().set(User::name, "Dup").set(User::role, "x"),
                    tx,
                )
                .await?;
            Err::<(), _>(Error::not_found("rollback"))
        }),
    )
    .await;
    let rb = User::filter(User::email.eq("rb@x.io"))
        .exists(db)
        .await
        .unwrap();
    json!({"inside": inside, "rolled": v, "counts": counts(db).await, "rb": rb})
}

fn built(b: &OrNew<User>) -> Value {
    json!([
        b.get(User::id).map(|i| i.into_inner()),
        b.get(User::email),
        b.get(User::name),
        b.get(User::role),
        b.get(User::logins),
        b.new_record()
    ])
}

/// findcreate.08 find_or_initialize_by.
async fn f08(db: &Db) -> Value {
    let (r, v) = logged(
        db,
        User::query().find_or_initialize_by(
            User::email.eq("flo@x.io"),
            User::new().set(User::name, "Dup"),
            db,
        ),
    )
    .await;
    let found = match r.unwrap() {
        OrNew::Found(u) => pair(user(&u, false), v),
        OrNew::New(_) => json!("unexpected"),
    };
    let (r, v) = logged(
        db,
        User::query().find_or_initialize_by(
            User::email.eq("init@x.io"),
            User::new()
                .set(User::name, "Init")
                .set(User::role, "member"),
            db,
        ),
    )
    .await;
    let new = r.unwrap();
    let shape = pair(built(&new), v);
    let OrNew::New(b) = new else {
        return json!("unexpected");
    };
    let (saved, v) = logged(db, b.create(db)).await;
    let saved = saved.unwrap();
    let saved = json!([true, v, saved.id.into_inner(), ts(&saved.created_at)]);
    let (r, v) = logged(
        db,
        User::query().find_or_initialize_by(User::email.eq("init@x.io"), User::new(), db),
    )
    .await;
    let again = match r.unwrap() {
        OrNew::Found(u) => pair(user(&u, false), v),
        OrNew::New(_) => json!("unexpected"),
    };
    json!({"found": found, "built": shape, "saved": saved, "built_again": again, "counts": counts(db).await})
}

fn created(r: Result<(User, bool)>, v: Vec<String>) -> Value {
    let (u, c) = r.unwrap();
    pair(user(&u, c), v)
}

/// findcreate.09 first_or_create / first_or_initialize over scopes.
async fn f09(db: &Db) -> Value {
    let (r, v) = logged(
        db,
        User::filter(User::role.eq("admin")).first_or_create(
            User::new()
                .set(User::email, "unused@x.io")
                .set(User::name, "Unused"),
            db,
        ),
    )
    .await;
    let admin = created(r, v);
    let (r, v) = logged(
        db,
        User::filter(User::role.eq("boss")).first_or_create(
            User::new()
                .set(User::email, "boss@x.io")
                .set(User::name, "Boss"),
            db,
        ),
    )
    .await;
    let boss = created(r, v);
    let (r, v) = logged(
        db,
        User::filter(User::role.eq("boss")).first_or_create(
            User::new()
                .set(User::email, "other@x.io")
                .set(User::name, "Other"),
            db,
        ),
    )
    .await;
    let boss_again = created(r, v);
    let (r, v) = logged(
        db,
        User::query().order(User::age.desc()).first_or_create(
            User::new()
                .set(User::email, "unused2@x.io")
                .set(User::name, "Unused")
                .set(User::role, "x"),
            db,
        ),
    )
    .await;
    let oldest = created(r, v);
    let (r, v) = logged(
        db,
        User::filter(User::role.eq("ghost")).first_or_initialize(
            User::new()
                .set(User::email, "ghost@x.io")
                .set(User::name, "Ghost"),
            db,
        ),
    )
    .await;
    let init = match r.unwrap() {
        OrNew::Found(u) => pair(user(&u, false), v),
        OrNew::New(b) => pair(
            json!([
                null,
                b.get(User::email),
                b.get(User::name),
                b.get(User::role),
                b.get(User::age),
                b.get(User::logins),
                false,
                false,
                null
            ]),
            v,
        ),
    };
    json!({"admin": admin, "boss": boss, "boss_again": boss_again, "oldest": oldest, "init": init, "counts": counts(db).await})
}

/// findcreate.10 only equality conditions fill the new record.
async fn f10(db: &Db) -> Value {
    fn shape(b: &OrNew<User>) -> Value {
        json!([
            b.get(User::id).map(Id::into_inner),
            b.get(User::email),
            b.get(User::name),
            b.get(User::role),
            b.get(User::age),
            !b.new_record()
        ])
    }
    let (r, v) = logged(
        db,
        User::filter(User::age.between(20, 30)).first_or_initialize(
            User::new()
                .set(User::email, "r@x.io")
                .set(User::name, "R")
                .set(User::role, "m"),
            db,
        ),
    )
    .await;
    let range = pair(shape(&r.unwrap()), v);
    let (r, v) = logged(
        db,
        User::filter(User::role.in_list(["a", "b"])).first_or_initialize(
            User::new().set(User::email, "a@x.io").set(User::name, "A"),
            db,
        ),
    )
    .await;
    let array = pair(shape(&r.unwrap()), v);
    let (r, v) = logged(
        db,
        User::filter(User::age.gt(90)).first_or_initialize(
            User::new()
                .set(User::email, "s@x.io")
                .set(User::name, "S")
                .set(User::role, "m"),
            db,
        ),
    )
    .await;
    let sql = pair(shape(&r.unwrap()), v);
    let (r, v) = logged(
        db,
        User::filter(User::role.ne("member") & User::age.is_null()).first_or_initialize(
            User::new()
                .set(User::email, "n@x.io")
                .set(User::name, "N")
                .set(User::role, "m"),
            db,
        ),
    )
    .await;
    let negated = pair(shape(&r.unwrap()), v);
    let (r, v) = logged(
        db,
        User::filter(User::role.eq("vip") & User::age.eq(99)).first_or_create(
            User::new()
                .set(User::email, "vip@x.io")
                .set(User::name, "Vip"),
            db,
        ),
    )
    .await;
    let (u, _) = r.unwrap();
    let two = pair(
        json!([u.id.into_inner(), u.email, u.name, u.role, u.age, true]),
        v,
    );
    json!({"range": range, "array": array, "sql": sql, "negated": negated, "two": two, "counts": counts(db).await})
}

macro_rules! check {
    ($db:expr, $q:expr) => {{
        let (r, v) = logged($db, $q.exists($db)).await;
        pair(json!(r.unwrap()), v)
    }};
}

/// findcreate.11 exists? in every form.
async fn f11(db: &Db) -> Value {
    let any = check!(db, User::query());
    let id = check!(db, User::filter(User::id.eq(Id::new(1))));
    let missing_id = check!(db, User::filter(User::id.eq(Id::new(99))));
    let attrs = check!(db, User::filter(User::email.eq("ada@x.io")));
    let attrs_miss = check!(db, User::filter(User::email.eq("nobody@x.io")));
    let sql = check!(db, User::filter(User::age.gt(40)));
    let zero = check!(db, User::filter(User::id.eq(Id::new(0))));
    let scope = check!(db, User::filter(User::role.eq("member")));
    let scope_arg = check!(
        db,
        User::filter(User::role.eq("member")).filter(User::age.eq(28))
    );
    let scope_miss = check!(
        db,
        User::filter(User::role.eq("member")).filter(User::role.eq("admin"))
    );
    let none = check!(db, User::query().none());
    let limit0 = check!(db, User::query().limit(0));
    let tags = check!(db, Tag::filter(Tag::name.eq("sql")));
    let notes = check!(db, Note::filter(Note::body.eq("beta")));
    json!({"any": any, "id": id, "missing_id": missing_id, "attrs": attrs, "attrs_miss": attrs_miss, "sql": sql, "zero": zero,
           "scope": scope, "scope_arg": scope_arg, "scope_miss": scope_miss, "none": none, "limit0": limit0, "tags": tags, "notes": notes})
}

macro_rules! five {
    ($db:expr, $q:expr) => {{
        let any = { let (r, v) = logged($db, $q.exists($db)).await; pair(json!(r.unwrap()), v) };
        let none = { let (r, v) = logged($db, $q.has_none($db)).await; pair(json!(r.unwrap()), v) };
        let one = { let (r, v) = logged($db, $q.exactly_one($db)).await; pair(json!(r.unwrap()), v) };
        let many = { let (r, v) = logged($db, $q.many($db)).await; pair(json!(r.unwrap()), v) };
        let empty = { let (r, v) = logged($db, $q.is_empty($db)).await; pair(json!(r.unwrap()), v) };
        json!({"any": any, "none": none, "one": one, "many": many, "empty": empty})
    }};
}

/// findcreate.12 any? / none? / one? / many? / empty? on unloaded relations.
async fn f12(db: &Db) -> Value {
    json!({
        "all": five!(db, User::query()),
        "member": five!(db, User::filter(User::role.eq("member"))),
        "admin": five!(db, User::filter(User::role.eq("admin"))),
        "guest": five!(db, User::filter(User::role.eq("guest"))),
        "ghost": five!(db, User::filter(User::role.eq("ghost"))),
    })
}

macro_rules! one_of {
    ($db:expr, $q:expr, $m:ident) => {{
        let (r, v) = logged($db, $q.$m($db)).await;
        pair(json!(r.unwrap()), v)
    }};
}

/// findcreate.13 the predicates with limit, offset, distinct and none.
async fn f13(db: &Db) -> Value {
    json!({
        "limit1_many": one_of!(db, User::query().limit(1), many),
        "limit2_many": one_of!(db, User::query().limit(2), many),
        "offset5_one": one_of!(db, User::query().offset(5), exactly_one),
        "offset5_many": one_of!(db, User::query().offset(5), many),
        "offset6_none": one_of!(db, User::query().offset(6), has_none),
        "offset6_any": one_of!(db, User::query().offset(6), exists),
        "limit0_any": one_of!(db, User::query().limit(0), exists),
        "limit0_none": one_of!(db, User::query().limit(0), has_none),
        "ordered_many": one_of!(db, User::query().order(User::age), many),
        "ordered_one": one_of!(db, User::filter(User::role.eq("guest")).order(User::age), exactly_one),
        "distinct_roles_many": one_of!(db, User::query().select(User::role).distinct(), many),
        "distinct_guest_one": one_of!(db, User::filter(User::role.eq("guest")).select(User::role).distinct(), exactly_one),
        "notes_beta_many": one_of!(db, Note::filter(Note::body.eq("beta")), many),
        "notes_kind_one": one_of!(db, Note::filter(Note::kind.eq("c") & Note::body.eq("epsilon")), exactly_one),
        "none_rel": one_of!(db, User::query().none(), many),
        "none_any": one_of!(db, User::query().none(), exists),
        "none_none": one_of!(db, User::query().none(), has_none),
    })
}

/// findcreate.14 loaded relations answer without a statement; the block forms load.
async fn f14(db: &Db) -> Value {
    let members = || User::filter(User::role.eq("member"));
    let (loaded, v) = logged(db, members().load(db)).await;
    let loaded = loaded.unwrap();
    let load = pair(json!(loaded.size()), v);
    let (r, v) = logged(db, async {
        json!([
            loaded.any(),
            loaded.has_none(),
            loaded.exactly_one(),
            loaded.many(),
            loaded.is_empty(),
            loaded.size(),
            true
        ])
    })
    .await;
    let predicates = pair(r, v);
    let (r, v) = logged(db, members().exists(db)).await;
    let exists = pair(json!(r.unwrap()), v);
    let (r, v) = logged(db, members().count(db)).await;
    let count = pair(json!(r.unwrap()), v);
    let age = |u: &User| u.age;
    let (rows, v) = logged(db, members().all(db)).await;
    let rows = rows.unwrap();
    let block_any = pair(json!(rows.iter().any(|u| age(u) == Some(28))), v.clone());
    let block_none = pair(json!(!rows.iter().any(|u| age(u) == Some(28))), v.clone());
    let block_one = pair(
        json!(rows.iter().filter(|u| age(u).is_none()).count() == 1),
        v.clone(),
    );
    let block_many = pair(
        json!(rows.iter().filter(|u| age(u) == Some(28)).count() > 1),
        v,
    );
    let (r, v) = logged(db, async {
        let a = User::filter(User::role.eq("guest"))
            .exists(db)
            .await
            .unwrap();
        let n = User::filter(User::role.eq("guest"))
            .has_none(db)
            .await
            .unwrap();
        json!([a, n])
    })
    .await;
    json!({"load": load, "predicates": predicates, "exists": exists, "count": count, "block_any": block_any,
           "block_none": block_none, "block_one": block_one, "block_many": block_many, "unloaded_after": pair(r, v)})
}

macro_rules! sole {
    ($db:expr, $q:expr, $f:expr) => {{
        let (r, v) = logged($db, $q.sole($db)).await;
        let value = match r {
            Ok(row) => json!($f(&row)),
            Err(e) => raised(&e),
        };
        pair(value, v)
    }};
}

/// findcreate.15 sole / find_sole_by.
async fn f15(db: &Db) -> Value {
    let name = |u: &User| u.name.clone();
    let whole = |u: &User| user(u, false);
    json!({
        "guest": sole!(db, User::filter(User::role.eq("guest")), name),
        "ghost": sole!(db, User::filter(User::role.eq("ghost")), name),
        "members": sole!(db, User::filter(User::role.eq("member")), name),
        "sole_email": sole!(db, User::filter(User::email.eq("ada@x.io")), name),
        "sole_admin": sole!(db, User::filter(User::role.eq("admin")), whole),
        "sole_two": sole!(db, User::filter(User::role.eq("member") & User::age.eq(28)), whole),
        "sole_none": sole!(db, User::filter(User::email.eq("nobody@x.io")), whole),
        "note_beta": sole!(db, Note::filter(Note::body.eq("beta")), |n: &Note| n.id.into_inner()),
        "note_pair": sole!(db, Note::filter(Note::kind.eq("a") & Note::body.eq("beta")), |n: &Note| n.id.into_inner()),
        "note_all": sole!(db, Note::query(), |n: &Note| n.id.into_inner()),
        "tag_sql": sole!(db, Tag::filter(Tag::kind.is_null()), |t: &Tag| t.name.clone()),
        "nil_attr": sole!(db, User::filter(User::age.is_null()), name),
        "ordered": sole!(db, User::filter(User::role.eq("guest")).order(User::name), name),
    })
}

/// findcreate.16 a second round of the race path after other writes.
async fn f16(db: &Db) -> Value {
    User::filter(User::role.eq("member"))
        .change()
        .set(User::logins, 1)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let again = cof(db, "ada@x.io", "Dup", "x").await;
    let (r, v) = logged(
        db,
        User::query().create_or_find_by(
            User::email.eq("last@x.io"),
            User::new()
                .set(User::name, "Last")
                .set(User::role, "guest")
                .set(User::age, 1),
            db,
        ),
    )
    .await;
    let (u, c) = r.unwrap();
    let made = pair(user(&u, c), v);
    let (r, v) = logged(
        db,
        User::query().find_or_create_by(User::email.eq("last@x.io"), User::new(), db),
    )
    .await;
    let (u, c) = r.unwrap();
    let find = pair(user(&u, c), v);
    let sole = sole!(db, User::filter(User::email.eq("last@x.io")), |u: &User| u
        .name
        .clone());
    let roles: Vec<(String, i64)> = User::query()
        .group(User::role)
        .order(User::role)
        .select((User::role, count()))
        .all(db)
        .await
        .unwrap();
    json!({"again": again, "made": made, "find": find, "sole": sole, "roles": roles, "counts": counts(db).await})
}
