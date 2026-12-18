//! Validations steps VL01..VL16. Every attempt prints ok / details / full messages in the order added.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Member, Org, Player, Team, User, UserContext};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("VL01", |db| Box::pin(vl01(db))),
    ("VL02", |db| Box::pin(vl02(db))),
    ("VL03", |db| Box::pin(vl03(db))),
    ("VL04", |db| Box::pin(vl04(db))),
    ("VL05", |db| Box::pin(vl05(db))),
    ("VL06", |db| Box::pin(vl06(db))),
    ("VL07", |db| Box::pin(vl07(db))),
    ("VL08", |db| Box::pin(vl08(db))),
    ("VL09", |db| Box::pin(vl09(db))),
    ("VL10", |db| Box::pin(vl10(db))),
    ("VL11", |db| Box::pin(vl11(db))),
    ("VL12", |db| Box::pin(vl12(db))),
    ("VL13", |db| Box::pin(vl13(db))),
    ("VL14", |db| Box::pin(vl14(db))),
    ("VL15", |db| Box::pin(vl15(db))),
    ("VL16", |db| Box::pin(vl16(db))),
];

fn errs(e: &ValidationErrors) -> Value {
    json!({"ok": false,
           "details": e.details().map(|(a, k, _)| json!([a, k.code()])).collect::<Vec<_>>(),
           "full": e.full_messages()})
}

fn outcome<T>(r: &Result<T, Error>) -> Value {
    match r {
        Ok(_) => json!({"ok": true}),
        Err(Error::Validation(e)) => errs(e),
        Err(other) => json!({"ok": false, "error": other.label()}),
    }
}

macro_rules! mk {
    ($s:expr) => {{
        let s = $s;
        User::new()
            .set(User::email, s.email)
            .set(User::org_id, s.org_id)
            .set(User::handle, s.handle)
            .set(User::nick, s.nick)
            .set(User::code, s.code)
            .set(User::slug, s.slug)
            .set(User::age, s.age)
            .set(User::kind, s.kind)
            .set(User::role, s.role)
            .set(User::bio, s.bio)
            .set(User::password, s.password)
            .set(User::note, s.note)
            .set(User::source, s.source)
            .set(User::status, s.status)
    }};
}

/// The attributes of a user to try. The typed builder sets each column once, so a step overrides fields here and
/// `create` / `validate_with` build the user from them.
#[derive(Clone)]
struct S {
    email: String,
    org_id: i32,
    handle: String,
    nick: String,
    code: Option<String>,
    slug: Option<String>,
    age: Option<i32>,
    kind: String,
    role: String,
    bio: Option<String>,
    password: Option<String>,
    note: Option<String>,
    source: Option<String>,
    status: String,
    ctx: Option<UserContext>,
}

macro_rules! setter {
    ($($f:ident: $t:ty),*) => {$(fn $f(mut self, v: impl Into<$t>) -> Self { self.$f = v.into(); self })*};
}

impl S {
    /// A user that passes every rule; `n` makes the unique columns distinct.
    fn n(n: i64) -> Self {
        Self {
            email: format!("u{n}@example.com"),
            org_id: 1,
            handle: format!("user{n}"),
            nick: format!("Nick{n}"),
            code: Some(format!("C{n}")),
            slug: None,
            age: None,
            kind: "user".into(),
            role: "member".into(),
            bio: None,
            password: Some("secret".into()),
            note: None,
            source: None,
            status: "active".into(),
            ctx: None,
        }
    }
    setter!(email: String, org_id: i32, handle: String, nick: String, code: Option<String>, slug: Option<String>,
            age: Option<i32>, kind: String, role: String, bio: Option<String>, password: Option<String>,
            source: Option<String>, status: String);
    fn context(mut self, c: UserContext) -> Self {
        self.ctx = Some(c);
        self
    }
    async fn create(self, db: &Db) -> Result<User, Error> {
        let c = self.ctx;
        let _ = c;
        mk!(self).create(db).await
    }
    async fn validate_with(self, db: &Db) -> Result<(), Error> {
        match self.ctx {
            Some(c) => mk!(self).context(c).validate_with(db).await,
            None => mk!(self).validate_with(db).await,
        }
    }
}

async fn users(db: &Db) -> i64 {
    User::query().count(db).await.unwrap()
}

/// VL01: a valid user; valid? then create.
async fn vl01(db: &Db) -> Value {
    let valid = outcome(&S::n(10).validate_with(db).await);
    let n = users(db).await;
    let created = outcome(&S::n(10).create(db).await);
    json!({"valid": valid, "before": n, "created": created, "after": users(db).await})
}

/// VL02: presence.
async fn vl02(db: &Db) -> Value {
    json!({"email_blank": outcome(&S::n(11).email("").create(db).await),
           "handle_blank": outcome(&S::n(11).handle("  ").create(db).await),
           "both": outcome(&S::n(11).email(" ").handle("").create(db).await)})
}

/// VL03: length.
async fn vl03(db: &Db) -> Value {
    json!({"short": outcome(&S::n(12).handle("ab").create(db).await),
           "long": outcome(&S::n(12).handle("abcdefghijklm").create(db).await),
           "exact_min": outcome(&S::n(12).handle("abc").validate_with(db).await),
           "bio": outcome(&S::n(12).bio(Some("x".repeat(21))).create(db).await),
           "bio_ok": outcome(&S::n(12).bio(Some("x".repeat(20))).validate_with(db).await)})
}

/// VL04: format.
async fn vl04(db: &Db) -> Value {
    let mut out = vec![];
    for e in ["plain", "a@b", "@b.c", "a b@c.d", "a@b@c.d"] {
        out.push(json!([
            e,
            outcome(&S::n(13).email(e).validate_with(db).await)
        ]));
    }
    json!(out)
}

/// VL05: uniqueness of email; the record itself.
async fn vl05(db: &Db) -> Value {
    let dup = outcome(&S::n(14).email("ann@example.com").create(db).await);
    let ann = User::find(Id::<User>::new(1), db).await.unwrap();
    let again = outcome(
        &ann.change()
            .set(User::email, "ann@example.com")
            .update(db)
            .await
            .map(|_| ()),
    );
    json!({"dup": dup, "self": again})
}

/// VL06: scope.
async fn vl06(db: &Db) -> Value {
    json!({"same_org": outcome(&S::n(15).handle("ann").create(db).await),
           "other_org": outcome(&S::n(16).handle("ann").org_id(2).create(db).await)})
}

/// VL07: case sensitivity.
async fn vl07(db: &Db) -> Value {
    json!({"nick_other_case": outcome(&S::n(17).nick("ANNIE").create(db).await),
           "nick_same": outcome(&S::n(17).nick("annie").validate_with(db).await),
           "email_other_case": outcome(&S::n(18).email("ANN@example.com").validate_with(db).await)})
}

/// VL08: uniqueness on a nil value (Rails compares IS NULL, so a second nil is taken).
async fn vl08(db: &Db) -> Value {
    json!({"nil_when_nil_exists": outcome(&S::n(19).code(None::<String>).validate_with(db).await),
           "set_value": outcome(&S::n(20).code(Some("Z9".to_owned())).validate_with(db).await),
           "taken_value": outcome(&S::n(21).code(Some("A1".to_owned())).validate_with(db).await)})
}

/// VL09: uniqueness with conditions (only active rows count).
async fn vl09(db: &Db) -> Value {
    json!({"vs_active": outcome(&S::n(22).slug(Some("beta".to_owned())).validate_with(db).await),
           "vs_archived_only": outcome(&S::n(23).slug(Some("alpha".to_owned())).status("archived").validate_with(db).await),
           "alpha_active": outcome(&S::n(24).slug(Some("alpha".to_owned())).validate_with(db).await)})
}

/// VL10: numericality.
async fn vl10(db: &Db) -> Value {
    let mut out = vec![];
    for age in [None, Some(17), Some(18), Some(119), Some(120), Some(0)] {
        out.push(json!([
            age,
            outcome(&S::n(25).age(age).validate_with(db).await)
        ]));
    }
    json!(out)
}

/// VL11: inclusion and exclusion.
async fn vl11(db: &Db) -> Value {
    json!({"kind_bad": outcome(&S::n(26).kind("boss").validate_with(db).await),
           "kind_ok": outcome(&S::n(26).kind("guest").validate_with(db).await),
           "role_root": outcome(&S::n(26).role("root").validate_with(db).await)})
}

/// VL12: custom validator.
async fn vl12(db: &Db) -> Value {
    json!({"admin": outcome(&S::n(27).handle("admin").validate_with(db).await),
           "root": outcome(&S::n(27).handle("root").validate_with(db).await),
           "fine": outcome(&S::n(27).handle("rooty").validate_with(db).await)})
}

/// VL13: contexts.
async fn vl13(db: &Db) -> Value {
    let no_password = outcome(&S::n(28).password(None).validate_with(db).await);
    let ann = User::find(Id::<User>::new(1), db).await.unwrap();
    let update_no_note = outcome(
        &ann.clone()
            .change()
            .set(User::bio, Some("hi".to_owned()))
            .update(db)
            .await
            .map(|_| ()),
    );
    let update_note = outcome(
        &ann.change()
            .set(User::note, Some("n".to_owned()))
            .update(db)
            .await
            .map(|_| ()),
    );
    let import_missing = outcome(
        &S::n(29)
            .context(UserContext::Import)
            .validate_with(db)
            .await,
    );
    let import_ok = outcome(
        &S::n(29)
            .source(Some("csv".to_owned()))
            .context(UserContext::Import)
            .validate_with(db)
            .await,
    );
    json!({"create_no_password": no_password, "update_no_note": update_no_note, "update_with_note": update_note,
           "import_missing": import_missing, "import_ok": import_ok})
}

/// VL14: required belongs_to and has_many presence.
async fn vl14(db: &Db) -> Value {
    let no_org = outcome(
        &Member::new()
            .set(Member::name, "m")
            .set(Member::org_id, None)
            .create(db)
            .await,
    );
    let bad_org = outcome(
        &Member::new()
            .set(Member::name, "m")
            .set(Member::org_id, Some(Id::<Org>::new(999)))
            .create(db)
            .await,
    );
    let ok = outcome(
        &Member::new()
            .set(Member::name, "m")
            .set(Member::org_id, Some(Id::<Org>::new(1)))
            .create(db)
            .await,
    );
    let no_players = outcome(&Team::new().set(Team::name, "empty").validate_with(db).await);
    let _ = (Player::query(), Org::query());
    json!({"no_org": no_org, "missing_org": bad_org, "ok": ok, "team_without_players": no_players})
}

/// VL15: several failures; valid? leaves no row.
async fn vl15(db: &Db) -> Value {
    let before = users(db).await;
    let many = S::n(30)
        .email("bad")
        .handle("a")
        .kind("x")
        .role("root")
        .bio(Some("y".repeat(30)))
        .validate_with(db)
        .await;
    json!({"many": outcome(&many), "rows_unchanged": users(db).await == before})
}

/// VL16: tallies.
async fn vl16(db: &Db) -> Value {
    json!({"users": users(db).await, "members": Member::query().count(db).await.unwrap()})
}
