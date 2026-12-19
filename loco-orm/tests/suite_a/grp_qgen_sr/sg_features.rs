//! Unit SG (D241): signed ids and `generates_token_for`. Behaviour runs on SQLite always and on
//! Postgres when `ORM_PG_URL` is set. The compile-time half is `tests/ui/sg_*.rs`.
//! `docs/guide/querying.md` §132.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{
    purpose, raw, token_for, Clock, ConnectOptions, MessageVerifier, MessageVerifiers, Signing,
};

purpose!(pub Invite = "invite");
purpose!(pub Reset = "reset");

#[model(table_name = "sg_users")]
pub struct SgUser {
    pub id: Id<SgUser>,
    pub name: String,
    pub digest: Option<String>,
}

#[model(table_name = "sg_slugs")]
pub struct SgSlug {
    #[primary_key]
    pub slug: String,
    pub title: String,
}

#[model(table_name = "sg_pairs", primary_key = (shop_id, id))]
pub struct SgPair {
    pub shop_id: i32,
    pub id: i32,
    pub label: String,
}

token_for!(pub Login for SgUser = "login");
token_for!(pub PasswordReset for SgUser = "password_reset", expires_in = Duration::from_secs(900),
    data = |user| -> Option<String> { user.digest.clone() });
token_for!(pub Slugged for SgSlug = "login");
token_for!(pub PairLogin for SgPair = "login");

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE sg_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, digest TEXT)",
    "CREATE TABLE sg_slugs (slug TEXT PRIMARY KEY, title TEXT NOT NULL)",
    "CREATE TABLE sg_pairs (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, label TEXT NOT NULL, PRIMARY KEY (shop_id, id))",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS sg_users",
    "DROP TABLE IF EXISTS sg_slugs",
    "DROP TABLE IF EXISTS sg_pairs",
    "CREATE TABLE sg_users (id bigserial PRIMARY KEY, name text NOT NULL, digest text)",
    "CREATE TABLE sg_slugs (slug text PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE sg_pairs (shop_id integer NOT NULL, id integer NOT NULL, label text NOT NULL, PRIMARY KEY (shop_id, id))",
];

/// A clock the test moves (Rails `travel`).
#[derive(Clone, Default)]
struct Travel(Arc<AtomicI64>);

impl Clock for Travel {
    fn now(&self) -> Timestamp {
        chrono::Utc::now() + chrono::Duration::seconds(self.0.load(Ordering::SeqCst))
    }
}

impl Travel {
    fn by(&self, seconds: i64) {
        self.0.fetch_add(seconds, Ordering::SeqCst);
    }
}

fn verifiers() -> MessageVerifiers {
    MessageVerifiers::new("secret").unwrap()
}

async fn open(url: &str, ddl: &[&str]) -> Result<(Db, Travel)> {
    let travel = Travel::default();
    let db = Db::connect_with(
        ConnectOptions::new(url.to_owned())
            .max_connections(1)
            .clock(travel.clone())
            .message_verifiers(verifiers()),
    )
    .await?;
    for statement in ddl {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok((db, travel))
}

// ---- the verifier (pure) -------------------------------------------------------------------

#[test]
fn verifier_round_trips_and_refuses_each_way_with_rails_reasons() {
    let now = chrono::Utc::now();
    let verifier = MessageVerifier::new("secret").unwrap();
    let token = verifier.generate(&vec![1, 2], Some("p"), None).unwrap();
    assert_eq!(
        verifier.verified::<Vec<i32>>(&token, Some("p"), now, None),
        Some(vec![1, 2])
    );

    // a flipped payload byte, a flipped signature, no separator, a wrong secret
    let (body, signature) = token.rsplit_once("--").unwrap();
    let forged = format!("{}--{signature}", body.replacen('e', "f", 1));
    let bad_signature = format!("{body}--{}", "0".repeat(signature.len()));
    for broken in [
        forged.as_str(),
        bad_signature.as_str(),
        "no separator",
        "x--zz",
        "",
    ] {
        let err = verifier
            .verify::<Vec<i32>>(broken, Some("p"), now, None)
            .unwrap_err();
        assert!(
            matches!(err, Error::InvalidSignature("mismatched digest")),
            "{broken}: {err:?}"
        );
    }
    let other = MessageVerifier::new("other").unwrap();
    assert!(matches!(
        other.verify::<Vec<i32>>(&token, Some("p"), now, None),
        Err(Error::InvalidSignature("mismatched digest"))
    ));

    // the purpose is signed in
    assert!(matches!(
        verifier.verify::<Vec<i32>>(&token, Some("q"), now, None),
        Err(Error::InvalidSignature("mismatched purpose"))
    ));
    assert!(matches!(
        verifier.verify::<Vec<i32>>(&token, None, now, None),
        Err(Error::InvalidSignature("mismatched purpose"))
    ));
}

#[test]
fn verifier_expiry_is_signed_in_and_checked_against_the_given_clock() {
    let now = chrono::Utc::now();
    let verifier = MessageVerifier::new("secret").unwrap();
    let token = verifier
        .generate("hello", None, Some(now + chrono::Duration::seconds(60)))
        .unwrap();
    assert_eq!(
        verifier
            .verified::<String>(&token, None, now, None)
            .as_deref(),
        Some("hello")
    );
    let later = now + chrono::Duration::seconds(61);
    assert!(matches!(
        verifier.verify::<String>(&token, None, later, None),
        Err(Error::InvalidSignature("expired"))
    ));
    // a message of the wrong shape is refused, not a panic
    assert!(matches!(
        verifier.verify::<Vec<i32>>(&token, None, now, None),
        Err(Error::InvalidSignature("invalid message"))
    ));
}

#[test]
fn rotation_accepts_old_secrets_and_calls_back() {
    let now = chrono::Utc::now();
    let old = MessageVerifier::new("old").unwrap();
    let token = old.generate(&7, None, None).unwrap();

    let called = Arc::new(AtomicBool::new(false));
    let seen = called.clone();
    let current = MessageVerifier::new("new")
        .unwrap()
        .rotate("old")
        .unwrap()
        .on_rotation(move || seen.store(true, Ordering::SeqCst));
    assert_eq!(current.verified::<i32>(&token, None, now, None), Some(7));
    assert!(called.load(Ordering::SeqCst));

    // a token the primary signed does not call back
    called.store(false, Ordering::SeqCst);
    let fresh = current.generate(&8, None, None).unwrap();
    assert_eq!(current.verified::<i32>(&fresh, None, now, None), Some(8));
    assert!(!called.load(Ordering::SeqCst));

    // the per-call callback
    let per_call = Arc::new(AtomicBool::new(false));
    let seen = per_call.clone();
    let callback = move || seen.store(true, Ordering::SeqCst);
    assert_eq!(
        current.verified::<i32>(&token, None, now, Some(&callback)),
        Some(7)
    );
    assert!(per_call.load(Ordering::SeqCst));
}

#[test]
fn an_empty_secret_is_a_configuration_error() {
    assert!(matches!(
        MessageVerifier::new(""),
        Err(Error::Configuration(_))
    ));
    assert!(matches!(
        MessageVerifier::new("a").unwrap().rotate(""),
        Err(Error::Configuration(_))
    ));
    assert!(matches!(
        MessageVerifiers::new(""),
        Err(Error::Configuration(_))
    ));
}

// ---- signed ids ----------------------------------------------------------------------------

async fn signed_id_checks(db: &Db, travel: &Travel) -> Result<()> {
    let ada = SgUser::new()
        .set(SgUser::name, "ada")
        .create()
        .on(db)
        .await?;
    let bob = SgUser::new()
        .set(SgUser::name, "bob")
        .create()
        .on(db)
        .await?;

    // round trip; the token names its record
    let token = ada.signed_id().on(db)?;
    assert_eq!(SgUser::find_signed(&token).on(db).await?, Some(ada.clone()));
    assert_ne!(token, bob.signed_id().on(db)?);
    assert_eq!(SgUser::find_signed("garbage").on(db).await?, None);
    assert!(matches!(
        SgUser::find_signed_or_fail("garbage").on(db).await,
        Err(Error::InvalidSignature("mismatched digest"))
    ));

    // purposes
    let invite = ada.signed_id_with(Signing::new().purpose::<Invite>()).on(db)?;
    assert_eq!(SgUser::find_signed(&invite).on(db).await?, None);
    assert_eq!(
        SgUser::find_signed_with(&invite, Signing::new().purpose::<Reset>())
            .on(db)
            .await?,
        None
    );
    assert_eq!(
        SgUser::find_signed_with(&invite, Signing::new().purpose::<Invite>())
            .on(db)
            .await?,
        Some(ada.clone())
    );
    assert!(matches!(
        SgUser::find_signed_or_fail_with(&invite, Signing::new().purpose::<Reset>())
            .on(db)
            .await,
        Err(Error::InvalidSignature("mismatched purpose"))
    ));

    // the purpose carries the model: a slug model cannot be opened with a user's token
    assert!(matches!(
        SgSlug::find_signed_or_fail(&token).on(db).await,
        Err(Error::InvalidSignature(_))
    ));

    // relations scope the lookup
    assert_eq!(
        SgUser::query()
            .filter(SgUser::name.eq("ada"))
            .find_signed(&token)
            .on(db)
            .await?,
        Some(ada.clone())
    );
    assert_eq!(
        SgUser::query()
            .filter(SgUser::name.eq("bob"))
            .find_signed(&token)
            .on(db)
            .await?,
        None
    );
    assert!(matches!(
        SgUser::query()
            .none()
            .find_signed_or_fail(&token)
            .on(db)
            .await,
        Err(Error::NotFound { .. })
    ));

    // expiry, in and at, on the pool's clock
    let short = ada.signed_id_with(Signing::new().expires_in(Duration::from_secs(60))).on(db)?;
    let at = ada.signed_id_with(
        Signing::new().expires_at(db.now() + chrono::Duration::seconds(60)),
    ).on(db)?;
    assert_eq!(SgUser::find_signed(&short).on(db).await?, Some(ada.clone()));
    travel.by(120);
    assert_eq!(SgUser::find_signed(&short).on(db).await?, None);
    assert_eq!(SgUser::find_signed(&at).on(db).await?, None);
    assert!(matches!(
        SgUser::find_signed_or_fail(&short).on(db).await,
        Err(Error::InvalidSignature("expired"))
    ));
    // a token with no expiry outlives it
    assert_eq!(SgUser::find_signed(&token).on(db).await?, Some(ada.clone()));

    // a destroyed record: nil, and NotFound on the bang
    ada.clone().destroy().on(db).await?;
    assert_eq!(SgUser::find_signed(&token).on(db).await?, None);
    assert!(matches!(
        SgUser::find_signed_or_fail(&token).on(db).await,
        Err(Error::NotFound { .. })
    ));

    // string and composite keys
    let slug = SgSlug::new()
        .set(SgSlug::slug, "hello")
        .set(SgSlug::title, "Hello")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        SgSlug::find_signed(&slug.signed_id().on(db)?).on(db).await?,
        Some(slug)
    );
    let pair = SgPair::new()
        .set(SgPair::shop_id, 2)
        .set(SgPair::id, 3)
        .set(SgPair::label, "x")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        SgPair::find_signed(&pair.signed_id().on(db)?).on(db).await?,
        Some(pair.clone())
    );
    assert_eq!(
        SgPair::query()
            .none()
            .find_signed(&pair.signed_id().on(db)?)
            .on(db)
            .await?,
        None
    );

    // a transaction signs with its pool's verifiers
    let tx = db.begin().await?;
    assert_eq!(
        SgPair::find_signed(&pair.signed_id().on(&tx)?).on(&tx).await?,
        Some(pair)
    );
    tx.rollback().await?;
    Ok(())
}

async fn verifier_config_checks(db: &Db) -> Result<()> {
    let bob = SgUser::new()
        .set(SgUser::name, "bob")
        .create()
        .on(db)
        .await?;
    let token = bob.signed_id().on(db)?;

    // per model: that model's own verifier signs, other models keep the pool's
    db.set_message_verifiers(verifiers().for_model::<SgUser>(MessageVerifier::new("custom")?));
    let custom = bob.signed_id().on(db)?;
    assert_eq!(
        SgUser::find_signed(&custom).on(db).await?,
        Some(bob.clone())
    );
    assert_eq!(SgUser::find_signed(&token).on(db).await?, None);
    let slug = SgSlug::new()
        .set(SgSlug::slug, "a-slug")
        .set(SgSlug::title, "T")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        SgSlug::find_signed(&slug.signed_id().on(db)?).on(db).await?,
        Some(slug)
    );

    // rotation through the registry: an old per-model secret still opens, and says so
    db.set_message_verifiers(verifiers().for_model::<SgUser>(MessageVerifier::new("custom")?));
    let rotated = verifiers().for_model::<SgUser>(MessageVerifier::new("newer")?.rotate("custom")?);
    db.set_message_verifiers(rotated);
    let called = Arc::new(AtomicBool::new(false));
    let seen = called.clone();
    let signing = Signing::new().on_rotation(move || seen.store(true, Ordering::SeqCst));
    assert_eq!(
        SgUser::find_signed_with(&custom, signing).on(db).await?,
        Some(bob.clone())
    );
    assert!(called.load(Ordering::SeqCst));

    // no verifiers: configuration errors, never a panic
    db.set_message_verifiers(MessageVerifiers::none());
    assert!(matches!(bob.signed_id().on(db), Err(Error::Configuration(m)) if m.contains("signed IDs")));
    assert!(matches!(
        SgUser::find_signed(&token).on(db).await,
        Err(Error::Configuration(_))
    ));
    assert!(matches!(
        bob.generate_token_for::<Login, _>().on(db),
        Err(Error::Configuration(_))
    ));
    db.set_message_verifiers(verifiers());
    Ok(())
}

// ---- generates_token_for -------------------------------------------------------------------

async fn token_checks(db: &Db, travel: &Travel) -> Result<()> {
    let user = SgUser::new()
        .set(SgUser::name, "eve")
        .set(SgUser::digest, "salt-1")
        .create()
        .on(db)
        .await?;
    let login = user.generate_token_for::<Login, _>().on(db)?;
    let reset = user.generate_token_for::<PasswordReset, _>().on(db)?;

    assert_eq!(
        SgUser::find_by_token_for::<Login>(&login).on(db).await?,
        Some(user.clone())
    );
    assert_eq!(
        SgUser::find_by_token_for_or_fail::<Login>(&login)
            .on(db)
            .await?,
        user
    );
    // a token is for its purpose only
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&login)
            .on(db)
            .await?,
        None
    );
    assert!(matches!(
        SgUser::find_by_token_for_or_fail::<PasswordReset>(&login)
            .on(db)
            .await,
        Err(Error::InvalidSignature("mismatched purpose"))
    ));
    assert_eq!(
        SgUser::find_by_token_for::<Login>("bad").on(db).await?,
        None
    );

    // a token for another model's purpose of the same name does not open here
    let slug = SgSlug::new()
        .set(SgSlug::slug, "s")
        .set(SgSlug::title, "T")
        .create()
        .on(db)
        .await?;
    let slug_token = slug.generate_token_for::<Slugged, _>().on(db)?;
    assert_eq!(
        SgSlug::find_by_token_for::<Slugged>(&slug_token)
            .on(db)
            .await?,
        Some(slug)
    );
    assert_eq!(
        SgUser::find_by_token_for::<Login>(&slug_token)
            .on(db)
            .await?,
        None
    );

    // relation form
    assert_eq!(
        SgUser::query()
            .filter(SgUser::name.eq("eve"))
            .find_by_token_for::<Login>(&login)
            .on(db)
            .await?,
        Some(user.clone())
    );
    assert_eq!(
        SgUser::query()
            .none()
            .find_by_token_for::<Login>(&login)
            .on(db)
            .await?,
        None
    );

    // composite key
    let pair = SgPair::new()
        .set(SgPair::shop_id, 1)
        .set(SgPair::id, 1)
        .set(SgPair::label, "p")
        .create()
        .on(db)
        .await?;
    let pair_token = pair.generate_token_for::<PairLogin, _>().on(db)?;
    assert_eq!(
        SgPair::find_by_token_for::<PairLogin>(&pair_token)
            .on(db)
            .await?,
        Some(pair)
    );

    // the embedded data: a changed digest ends the reset token, the login token is unaffected
    let changed = user
        .change()
        .set(SgUser::digest, "salt-2")
        .update()
        .on(db)
        .await?;
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&reset)
            .on(db)
            .await?,
        None
    );
    assert!(matches!(
        SgUser::find_by_token_for_or_fail::<PasswordReset>(&reset)
            .on(db)
            .await,
        Err(Error::InvalidSignature(_))
    ));
    assert_eq!(
        SgUser::find_by_token_for::<Login>(&login).on(db).await?,
        Some(changed.clone())
    );

    // the expiry: the reset token lives 15 minutes, the login token forever
    let fresh = changed.generate_token_for::<PasswordReset, _>().on(db)?;
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&fresh)
            .on(db)
            .await?,
        Some(changed.clone())
    );
    travel.by(24 * 3600);
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&fresh)
            .on(db)
            .await?,
        None
    );
    assert!(matches!(
        SgUser::find_by_token_for_or_fail::<PasswordReset>(&fresh)
            .on(db)
            .await,
        Err(Error::InvalidSignature("expired"))
    ));
    assert_eq!(
        SgUser::find_by_token_for::<Login>(&login).on(db).await?,
        Some(changed.clone())
    );

    // a vanished row: None, and NotFound on the bang
    changed.destroy().on(db).await?;
    assert_eq!(
        SgUser::find_by_token_for::<Login>(&login).on(db).await?,
        None
    );
    assert!(matches!(
        SgUser::find_by_token_for_or_fail::<Login>(&login)
            .on(db)
            .await,
        Err(Error::NotFound { .. })
    ));
    Ok(())
}

/// The guide's examples (§132).
async fn guide_checks(db: &Db) -> Result<()> {
    let user = SgUser::new()
        .set(SgUser::name, "guide")
        .set(SgUser::digest, "d1")
        .create()
        .on(db)
        .await?;
    let token = user.signed_id().on(db)?;
    assert_eq!(
        SgUser::find_signed(&token).on(db).await?,
        Some(user.clone())
    );
    let invite = user.signed_id_with(
        Signing::new()
            .purpose::<Invite>()
            .expires_in(Duration::from_secs(3600)),
    ).on(db)?;
    assert_eq!(
        SgUser::find_signed_with(&invite, Signing::new().purpose::<Invite>())
            .on(db)
            .await?,
        Some(user.clone())
    );
    let token = user.generate_token_for::<PasswordReset, _>().on(db)?;
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&token)
            .on(db)
            .await?,
        Some(user.clone())
    );
    assert_eq!(
        SgUser::find_by_token_for_or_fail::<PasswordReset>(&token)
            .on(db)
            .await?,
        user
    );
    db.set_message_verifiers(MessageVerifiers::new("another secret")?);
    assert_eq!(
        SgUser::find_by_token_for::<PasswordReset>(&token)
            .on(db)
            .await?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn guide_signed_ids() -> Result<()> {
    let (db, _) = open("sqlite::memory:", &SQLITE_DDL).await?;
    guide_checks(&db).await
}

#[tokio::test]
async fn guide_generated_tokens() -> Result<()> {
    let (db, travel) = open("sqlite::memory:", &SQLITE_DDL).await?;
    token_checks(&db, &travel).await
}

#[tokio::test]
async fn sqlite_signed_ids() -> Result<()> {
    let (db, travel) = open("sqlite::memory:", &SQLITE_DDL).await?;
    signed_id_checks(&db, &travel).await?;
    verifier_config_checks(&db).await
}

#[tokio::test]
async fn sqlite_tokens() -> Result<()> {
    let (db, travel) = open("sqlite::memory:", &SQLITE_DDL).await?;
    token_checks(&db, &travel).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sg_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let (db, travel) = open(&url, &POSTGRES_DDL).await?;
    signed_id_checks(&db, &travel).await?;
    verifier_config_checks(&db).await?;
    let (db, travel) = open(&url, &POSTGRES_DDL).await?;
    token_checks(&db, &travel).await?;
    guide_checks(&db).await?;
    for table in ["sg_users", "sg_slugs", "sg_pairs"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
