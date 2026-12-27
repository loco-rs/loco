//! Rails `encryption_schemes_test.rb` and `extended_deterministic_queries_test.rb`, ported row by
//! row (previous schemes, custom encryptors, queries over every scheme a value may be stored
//! under). Each test runs on SQLite, then on PostgreSQL when `ORM_PG_URL` is set.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use crate::scratch;
use loco_orm::encryption::ErrorKind;
use loco_orm::encryption_context::without_encryption;
use loco_orm::prelude::*;
use loco_orm::query::OrNew;
use loco_orm::raw;
use loco_orm::{
    Encrypted, EncryptionConfig, EncryptionError, Encryptor, Previous, Scheme, TextCodec,
};
use std::sync::OnceLock;

fn build(plain_ok: bool, det: &str) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "p", "deterministic_key": det,
        "key_derivation_salt": "salt", "support_unencrypted_data": plain_ok,
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}

static STRICT: OnceLock<Encryptor> = OnceLock::new();
static LENIENT: OnceLock<Encryptor> = OnceLock::new();
static STRICT_12345: OnceLock<Encryptor> = OnceLock::new();
fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| build(false, "d"))
}
fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| build(true, "d"))
}
fn strict_12345() -> &'static Encryptor {
    STRICT_12345.get_or_init(|| build(false, "12345"))
}

/// Rails' `TestEncryptor`: a fixed map from clear value to stored text.
struct Map(&'static [(&'static str, &'static str)]);
impl TextCodec for Map {
    fn encrypt(&self, clear: &str) -> Result<String, EncryptionError> {
        Ok(self
            .0
            .iter()
            .find(|(c, _)| *c == clear)
            .map_or(clear, |(_, e)| e)
            .to_owned())
    }
    fn decrypt(&self, stored: &str) -> Result<String, EncryptionError> {
        self.0
            .iter()
            .find(|(_, e)| *e == stored)
            .map(|(c, _)| (*c).to_owned())
            .ok_or_else(|| EncryptionError::of(ErrorKind::Decryption, "no match"))
    }
}
const M01: Map = Map(&[("0", "1")]);
const M12: Map = Map(&[("1", "2")]);
const M23: Map = Map(&[("2", "3")]);

// ---- schemes: the authors table ------------------------------------------------------------

/// `encrypts :name, previous: { deterministic: true }`, unencrypted data refused.
pub struct Plain;
impl Scheme for Plain {
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: strict,
            deterministic: true,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}
/// `encrypts :name, encryptor: TestEncryptor.new("1" => "2")`.
pub struct Custom1;
impl Scheme for Custom1 {
    fn codec() -> Option<&'static dyn TextCodec> {
        Some(&M12)
    }
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}
/// `encrypts :name, encryptor: TestEncryptor.new("2" => "3"), previous: { encryptor: .. }`.
pub struct Custom2;
impl Scheme for Custom2 {
    fn codec() -> Option<&'static dyn TextCodec> {
        Some(&M23)
    }
    fn previous_codecs() -> &'static [&'static dyn TextCodec] {
        &[&M12]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// Global previous schemes that are custom encryptors, unencrypted data refused.
pub struct GlobalStrict;
impl Scheme for GlobalStrict {
    fn previous_codecs() -> &'static [&'static dyn TextCodec] {
        &[&M01, &M12]
    }
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}
/// The same with unencrypted data supported.
pub struct GlobalLenient;
impl Scheme for GlobalLenient {
    fn previous_codecs() -> &'static [&'static dyn TextCodec] {
        &[&M01, &M12]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
const GLOBAL_DET: &[Previous] = &[
    Previous {
        encryptor: strict_12345,
        deterministic: true,
        downcase: true,
    },
    Previous {
        encryptor: strict_12345,
        deterministic: true,
        downcase: false,
    },
];
const GLOBAL_MIXED: &[Previous] = &[
    Previous {
        encryptor: strict_12345,
        deterministic: false,
        downcase: true,
    },
    Previous {
        encryptor: strict_12345,
        deterministic: true,
        downcase: false,
    },
];
/// `encrypts :name, deterministic: true, downcase: false` over deterministic previous schemes.
pub struct Fixed;
impl Scheme for Fixed {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    fn previous() -> &'static [Previous] {
        GLOBAL_DET
    }
    fn encryptor() -> &'static Encryptor {
        strict_12345()
    }
}
/// Previous schemes of another deterministic nature are ignored.
pub struct Mixed;
impl Scheme for Mixed {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    fn previous() -> &'static [Previous] {
        GLOBAL_MIXED
    }
    fn encryptor() -> &'static Encryptor {
        strict_12345()
    }
}
/// `deterministic: { fixed: false }`.
pub struct Floating;
impl Scheme for Floating {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        GLOBAL_DET
    }
    fn encryptor() -> &'static Encryptor {
        strict_12345()
    }
}

#[model(table_name = "er_queries_authors")]
pub struct RawAuthor {
    pub id: Id<RawAuthor>,
    pub name: Option<String>,
}
#[model(table_name = "er_queries_authors")]
pub struct PlainAuthor {
    pub id: Id<PlainAuthor>,
    pub name: Option<Encrypted<Plain>>,
}
#[model(table_name = "er_queries_authors")]
pub struct Author1 {
    pub id: Id<Author1>,
    pub name: Option<Encrypted<Custom1>>,
}
#[model(table_name = "er_queries_authors")]
pub struct Author2 {
    pub id: Id<Author2>,
    pub name: Option<Encrypted<Custom2>>,
}
#[model(table_name = "er_queries_authors")]
pub struct StrictAuthor {
    pub id: Id<StrictAuthor>,
    pub name: Option<Encrypted<GlobalStrict>>,
}
#[model(table_name = "er_queries_authors")]
pub struct LenientAuthor {
    pub id: Id<LenientAuthor>,
    pub name: Option<Encrypted<GlobalLenient>>,
}
#[model(table_name = "er_queries_authors")]
pub struct FixedAuthor {
    pub id: Id<FixedAuthor>,
    pub name: Option<Encrypted<Fixed>>,
}
#[model(table_name = "er_queries_authors")]
pub struct MixedAuthor {
    pub id: Id<MixedAuthor>,
    pub name: Option<Encrypted<Mixed>>,
}
#[model(table_name = "er_queries_authors")]
pub struct FloatingAuthor {
    pub id: Id<FloatingAuthor>,
    pub name: Option<Encrypted<Floating>>,
}

// ---- schemes: the books table --------------------------------------------------------------

pub struct BookDet;
impl Scheme for BookDet {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
pub struct BookDown;
impl Scheme for BookDown {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
pub struct BookOut;
impl Scheme for BookOut {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
pub struct BookIn;
impl Scheme for BookIn {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(true);
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// The configuration refuses unencrypted data; the attribute opts in.
pub struct BookInCfgOff;
impl Scheme for BookInCfgOff {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(true);
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}

#[model(table_name = "er_queries_books")]
pub struct UnencryptedBook {
    pub id: Id<UnencryptedBook>,
    pub name: Option<String>,
}
#[model(table_name = "er_queries_books")]
pub struct EncryptedBook {
    pub id: Id<EncryptedBook>,
    pub name: Option<Encrypted<BookDet>>,
}
#[model(table_name = "er_queries_books")]
pub struct DowncaseBook {
    pub id: Id<DowncaseBook>,
    pub name: Option<Encrypted<BookDown>>,
}
#[model(table_name = "er_queries_books")]
pub struct OptedOutBook {
    pub id: Id<OptedOutBook>,
    pub name: Option<Encrypted<BookOut>>,
}
#[model(table_name = "er_queries_books")]
pub struct OptedInBook {
    pub id: Id<OptedInBook>,
    pub name: Option<Encrypted<BookIn>>,
}
#[model(table_name = "er_queries_books")]
pub struct OptedInCfgOffBook {
    pub id: Id<OptedInCfgOffBook>,
    pub name: Option<Encrypted<BookInCfgOff>>,
}

// ---- harness -------------------------------------------------------------------------------

static PG_LOCK: scratch::Serial = scratch::Serial::new("enc_rows_queries_PG_LOCK");

async fn fresh(db: &Db, pg: bool) {
    let id = if pg {
        "BIGSERIAL PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY"
    };
    for t in ["er_queries_authors", "er_queries_books"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!("CREATE TABLE {t} (id {id}, name TEXT)"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

macro_rules! both {
    ($name:ident, $body:ident) => {
        #[tokio::test]
        async fn $name() {
            let db = Db::connect("sqlite::memory:").await.unwrap();
            fresh(&db, false).await;
            $body(&db).await;
            let Ok(url) = crate::common::pg_url() else {
                eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
                return;
            };
            let _guard = PG_LOCK.lock().await;
            let db = Db::connect(&url).await.unwrap();
            fresh(&db, true).await;
            $body(&db).await;
            raw::execute("DROP TABLE er_queries_authors")
                .run()
                .on(&db)
                .await
                .unwrap();
            raw::execute("DROP TABLE er_queries_books")
                .run()
                .on(&db)
                .await
                .unwrap();
        }
    };
}

/// What the author's `name` column holds on disk.
async fn stored(db: &Db, id: i64) -> String {
    RawAuthor::find(Id::new(id))
        .on(db)
        .await
        .unwrap()
        .name
        .unwrap()
}
// ---- encryption_schemes_test.rb ------------------------------------------------------------

async fn can_decrypt_with_a_different_scheme(db: &Db) {
    let author = PlainAuthor::new()
        .set(PlainAuthor::name, Some(Encrypted::new("david")))
        .create()
        .on(db)
        .await
        .unwrap();
    let id = *author.id.get();
    // The old scheme was deterministic: that is how `previous.first.serialize("dhh")` stores it.
    let old = strict().encrypt("dhh", true).unwrap();
    Box::pin(without_encryption(async {
        author
            .change()
            .set(PlainAuthor::name, Some(Encrypted::new(old.clone())))
            .update()
            .on(db)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(stored(db, id).await, old);
    let reloaded = PlainAuthor::find(Id::new(id)).on(db).await.unwrap();
    assert_eq!(reloaded.name.unwrap().0, "dhh");
    assert!(Encrypted::<Plain>::encrypted(&stored(db, id).await));
}
both!(
    encryption__encryption_schemes__test_can_decrypt_encrypted_value_encrypted_with_a_different_encryption_scheme,
    can_decrypt_with_a_different_scheme
);

async fn invalid_clear_values_still_fail(db: &Db) {
    let author = without_encryption(async {
        PlainAuthor::new()
            .set(
                PlainAuthor::name,
                Some(Encrypted::new("unencrypted author")),
            )
            .create()
            .on(db)
            .await
            .unwrap()
    })
    .await;
    assert!(PlainAuthor::find(Id::new(*author.id.get()))
        .on(db)
        .await
        .is_err());
    let err = Encrypted::<Plain>::decrypt_text("unencrypted author").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Decryption);
}
both!(
    encryption__encryption_schemes__test_when_defining_previous_encryption_schemes_you_still_get_decryption_errors_when_using_invalid_clear_values,
    invalid_clear_values_still_fail
);

async fn custom_encryptor(db: &Db) {
    let author = Author1::new()
        .set(Author1::name, Some(Encrypted::new("1")))
        .create()
        .on(db)
        .await
        .unwrap();
    let id = *author.id.get();
    assert_eq!(
        Author1::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "1"
    );
    assert_eq!(stored(db, id).await, "2");
    assert!(Encrypted::<Custom1>::encrypted(&stored(db, id).await));
}
both!(
    encryption__encryption_schemes__test_use_a_custom_encryptor,
    custom_encryptor
);

async fn find_by_2(db: &Db, plain: &str) -> Option<Author2> {
    Author2::filter(Author2::name.in_list(Encrypted::<Custom2>::candidates(plain)))
        .first()
        .on(db)
        .await
        .unwrap()
}
async fn previous_contexts(db: &Db) {
    let author = Author2::new()
        .set(Author2::name, Some(Encrypted::new("2")))
        .create()
        .on(db)
        .await
        .unwrap();
    let id = *author.id.get();
    assert_eq!(
        Author2::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "2"
    );
    assert_eq!(*find_by_2(db, "2").await.unwrap().id.get(), id);
    assert!(Encrypted::<Custom2>::encrypted(&stored(db, id).await));

    let raw_author = RawAuthor::find(Id::new(id)).on(db).await.unwrap();
    raw_author
        .change()
        .set(RawAuthor::name, Some("1".to_owned()))
        .update()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Author2::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "1"
    );
    assert_eq!(*find_by_2(db, "1").await.unwrap().id.get(), id);
    assert!(!Encrypted::<Custom2>::encrypted(&stored(db, id).await));
}
both!(
    encryption__encryption_schemes__test_support_previous_contexts,
    previous_contexts
);

/// Rails `without_encryption { create name: previous_type.serialize(..) }`.
async fn store_plain(db: &Db, text: &str) -> i64 {
    let made = without_encryption(async {
        StrictAuthor::new()
            .set(StrictAuthor::name, Some(Encrypted::new(text)))
            .create()
            .on(db)
            .await
            .unwrap()
    })
    .await;
    *made.id.get()
}
async fn global_previous(db: &Db) {
    assert_eq!(Encrypted::<GlobalStrict>::previous_scheme_count(), 2);
    let id = store_plain(db, &M01.encrypt("1").unwrap()).await;
    assert_eq!(
        StrictAuthor::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "0"
    );
    let id = store_plain(db, &M12.encrypt("2").unwrap()).await;
    assert_eq!(
        StrictAuthor::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "1"
    );
}
both!(
    encryption__encryption_schemes__test_use_global_previous_schemes_to_decrypt_data_encrypted_with_previous_schemes,
    global_previous
);

async fn global_previous_with_unencrypted(db: &Db) {
    assert_eq!(Encrypted::<GlobalLenient>::previous_scheme_count(), 3);
    for (text, want) in [
        (M01.encrypt("1").unwrap(), "0"),
        (M12.encrypt("2").unwrap(), "1"),
    ] {
        let made = without_encryption(async {
            LenientAuthor::new()
                .set(LenientAuthor::name, Some(Encrypted::new(text)))
                .create()
                .on(db)
                .await
                .unwrap()
        })
        .await;
        let read = LenientAuthor::find(Id::new(*made.id.get()))
            .on(db)
            .await
            .unwrap();
        assert_eq!(read.name.unwrap().0, want);
    }
}
both!(
    encryption__encryption_schemes__test_use_global_previous_schemes_to_decrypt_data_encrypted_with_previous_schemes_with_unencrypted_data,
    global_previous_with_unencrypted
);

async fn ciphertext_when_all_fail_and_unencrypted_is_on(db: &Db) {
    let made = without_encryption(async {
        LenientAuthor::new()
            .set(LenientAuthor::name, Some(Encrypted::new("some ciphertext")))
            .create()
            .on(db)
            .await
            .unwrap()
    })
    .await;
    let read = LenientAuthor::find(Id::new(*made.id.get()))
        .on(db)
        .await
        .unwrap();
    assert_eq!(read.name.unwrap().0, "some ciphertext");
}
both!(
    encryption__encryption_schemes__test_returns_ciphertext_all_the_previous_schemes_fail_to_decrypt_and_support_for_unencrypted_data_is_on,
    ciphertext_when_all_fail_and_unencrypted_is_on
);

async fn error_when_all_fail(db: &Db) {
    let id = store_plain(db, "some invalid ciphertext").await;
    assert!(StrictAuthor::find(Id::new(id)).on(db).await.is_err());
    let err = Encrypted::<GlobalStrict>::decrypt_text("some invalid ciphertext").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Decryption);
}
both!(
    encryption__encryption_schemes__test_raise_decryption_error_when_all_the_previous_schemes_fail_to_decrypt,
    error_when_all_fail
);

async fn fixed_uses_the_oldest(db: &Db) {
    let made = FixedAuthor::new()
        .set(FixedAuthor::name, Some(Encrypted::new("STEPHEN KING")))
        .create()
        .on(db)
        .await
        .unwrap();
    let read = FixedAuthor::find(Id::new(*made.id.get()))
        .on(db)
        .await
        .unwrap();
    assert_eq!(read.name.unwrap().0, "stephen king");
}
both!(
    encryption__encryption_schemes__test_deterministic_encryption_is_fixed_by_default_it_will_always_use_the_oldest_scheme_to_encrypt_data,
    fixed_uses_the_oldest
);

async fn different_nature_is_ignored(db: &Db) {
    let made = MixedAuthor::new()
        .set(MixedAuthor::name, Some(Encrypted::new("STEPHEN KING")))
        .create()
        .on(db)
        .await
        .unwrap();
    let read = MixedAuthor::find(Id::new(*made.id.get()))
        .on(db)
        .await
        .unwrap();
    assert_eq!(read.name.unwrap().0, "STEPHEN KING");
}
both!(
    encryption__encryption_schemes__test_don_t_use_global_previous_schemes_with_a_different_deterministic_nature,
    different_nature_is_ignored
);

async fn floating_uses_the_newest(db: &Db) {
    let made = FloatingAuthor::new()
        .set(FloatingAuthor::name, Some(Encrypted::new("STEPHEN KING")))
        .create()
        .on(db)
        .await
        .unwrap();
    let read = FloatingAuthor::find(Id::new(*made.id.get()))
        .on(db)
        .await
        .unwrap();
    assert_eq!(read.name.unwrap().0, "STEPHEN KING");
}
both!(
    encryption__encryption_schemes__test_deterministic_encryption_will_use_the_newest_encryption_scheme_to_encrypt_data_when_setting_it_to_fixed_false,
    floating_uses_the_newest
);

async fn previous_schemes_in_queries(db: &Db) {
    let made = FixedAuthor::new()
        .set(FixedAuthor::name, Some(Encrypted::new("STEPHEN KING")))
        .create()
        .on(db)
        .await
        .unwrap();
    for q in ["STEPHEN KING", "stephen king"] {
        let found =
            FixedAuthor::filter(FixedAuthor::name.in_list(Encrypted::<Fixed>::candidates(q)))
                .first()
                .on(db)
                .await
                .unwrap();
        assert_eq!(found.map(|a| *a.id.get()), Some(*made.id.get()), "{q}");
    }
}
both!(
    encryption__encryption_schemes__test_use_global_previous_schemes_when_performing_queries,
    previous_schemes_in_queries
);

async fn different_nature_in_queries(db: &Db) {
    let made = MixedAuthor::new()
        .set(MixedAuthor::name, Some(Encrypted::new("STEPHEN KING")))
        .create()
        .on(db)
        .await
        .unwrap();
    let find = |q: &'static str| async move {
        MixedAuthor::filter(MixedAuthor::name.in_list(Encrypted::<Mixed>::candidates(q)))
            .first()
            .on(db)
            .await
            .unwrap()
    };
    assert_eq!(
        find("STEPHEN KING").await.map(|a| *a.id.get()),
        Some(*made.id.get())
    );
    assert!(find("stephen king").await.is_none());
}
both!(
    encryption__encryption_schemes__test_don_t_use_global_previous_schemes_with_a_different_deterministic_nature_when_performing_queries,
    different_nature_in_queries
);

// ---- extended_deterministic_queries_test.rb ------------------------------------------------

/// `Model.find_by(name: "Dune")` and `Model.where("id > 0").find_by(name: "Dune")`.
macro_rules! finds {
    ($model:ident, $scheme:ty, $db:expr, $name:expr) => {{
        let cands = || $model::name.in_list(Encrypted::<$scheme>::candidates($name));
        let core = $model::filter(cands()).first().on($db).await.unwrap();
        let relation = $model::filter($model::id.gt(Id::new(0)))
            .filter(cands())
            .first()
            .on($db)
            .await
            .unwrap();
        (core.is_some(), relation.is_some())
    }};
}

async fn unencrypted_book(db: &Db, name: &str) {
    UnencryptedBook::new()
        .set(UnencryptedBook::name, Some(name.to_owned()))
        .create()
        .on(db)
        .await
        .unwrap();
}
async fn encrypted_book(db: &Db, name: &str) {
    EncryptedBook::new()
        .set(EncryptedBook::name, Some(Encrypted::new(name)))
        .create()
        .on(db)
        .await
        .unwrap();
}

async fn finds_unencrypted(db: &Db) {
    unencrypted_book(db, "Dune").await;
    assert_eq!(finds!(EncryptedBook, BookDet, db, "Dune"), (true, true));
}
both!(
    encryption__extended_deterministic_queries__test_finds_records_when_data_is_unencrypted,
    finds_unencrypted
);

async fn finds_encrypted(db: &Db) {
    encrypted_book(db, "Dune").await;
    assert_eq!(finds!(EncryptedBook, BookDet, db, "Dune"), (true, true));
}
both!(
    encryption__extended_deterministic_queries__test_finds_records_when_data_is_encrypted,
    finds_encrypted
);

/// `find_by("name" => "Dune")`: the column is looked up by its name.
async fn string_attribute_names(db: &Db) {
    unencrypted_book(db, "Dune").await;
    encrypted_book(db, "Dune").await;
    let name = EncryptedBook::column_named("name").expect("a column called name");
    let found = EncryptedBook::filter(name.eq_text("Dune"))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
    assert!(EncryptedBook::column_named("nope").is_none());
    assert!(EncryptedBook::find_by(name.eq_text("Other"))
        .on(db)
        .await
        .unwrap()
        .is_none());
}
both!(
    encryption__extended_deterministic_queries__test_works_well_with_string_attribute_names,
    string_attribute_names
);

async fn downcased(db: &Db) {
    DowncaseBook::new()
        .set(DowncaseBook::name, Some(Encrypted::new("Dune")))
        .create()
        .on(db)
        .await
        .unwrap();
    assert!(finds!(DowncaseBook, BookDown, db, "DUNE").0);
}
both!(
    encryption__extended_deterministic_queries__test_works_well_with_downcased_attributes,
    downcased
);

/// Rails' clean-text "previous type" downcases like the scheme: a lowercase legacy plaintext row
/// is found by a mixed-case query, a mixed-case legacy row is not.
async fn downcased_clean_text(db: &Db) {
    unencrypted_book(db, "dune").await;
    unencrypted_book(db, "Arrakis").await;
    assert!(finds!(DowncaseBook, BookDown, db, "DUNE").0);
    assert!(!finds!(DowncaseBook, BookDown, db, "Arrakis").0);
}
both!(
    encryption__extended_deterministic_queries__test_downcased_clean_text_candidate,
    downcased_clean_text
);

async fn find_or_create(db: &Db) {
    for _ in 0..2 {
        let cond = EncryptedBook::name.in_list(Encrypted::<BookDet>::candidates("Dune"));
        EncryptedBook::filter(EncryptedBook::id.gt(Id::new(0)))
            .find_or_create_by(
                cond,
                EncryptedBook::new().set(EncryptedBook::name, Some(Encrypted::new("Dune"))),
            )
            .on(db)
            .await
            .unwrap();
        assert!(finds!(EncryptedBook, BookDet, db, "Dune").0);
    }
    assert_eq!(EncryptedBook::all().on(db).await.unwrap().len(), 1);
}
both!(
    encryption__extended_deterministic_queries__test_find_or_create_by_works,
    find_or_create
);

async fn does_not_mutate(db: &Db) {
    let cands = Encrypted::<BookDet>::candidates("Dune");
    let before: Vec<String> = cands.iter().map(|c| c.0.clone()).collect();
    let built = EncryptedBook::filter(EncryptedBook::id.gt(Id::new(0)))
        .find_or_initialize_by(
            EncryptedBook::name.in_list(cands.clone()),
            EncryptedBook::new().set(EncryptedBook::name, Some(Encrypted::new("Dune"))),
        )
        .on(db)
        .await
        .unwrap();
    assert!(matches!(built, OrNew::New(_)));
    assert_eq!(built.get(EncryptedBook::name).unwrap().0, "Dune");
    let after: Vec<String> = cands.iter().map(|c| c.0.clone()).collect();
    assert_eq!(before, after);
}
both!(
    encryption__extended_deterministic_queries__test_does_not_mutate_arguments,
    does_not_mutate
);

async fn first_or_create(db: &Db) {
    EncryptedBook::filter(EncryptedBook::name.eq(Encrypted::new("Dune")))
        .first_or_create(EncryptedBook::new())
        .on(db)
        .await
        .unwrap();
    let exists = EncryptedBook::filter(
        EncryptedBook::name.in_list(Encrypted::<BookDet>::candidates("Dune")),
    )
    .exists()
    .on(db)
    .await
    .unwrap();
    assert!(exists);
}
both!(
    encryption__extended_deterministic_queries__test_where_first_or_create_works,
    first_or_create
);

async fn exists_works(db: &Db) {
    encrypted_book(db, "Dune").await;
    let q = EncryptedBook::filter(
        EncryptedBook::name.in_list(Encrypted::<BookDet>::candidates("Dune")),
    );
    assert!(q.exists().on(db).await.unwrap());
}
both!(
    encryption__extended_deterministic_queries__test_exists_works,
    exists_works
);

async fn opted_out_cannot_find_unencrypted(db: &Db) {
    unencrypted_book(db, "Dune").await;
    assert_eq!(finds!(OptedOutBook, BookOut, db, "Dune"), (false, false));
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_out_at_the_attribute_level_cannot_find_unencrypted_data,
    opted_out_cannot_find_unencrypted
);

async fn opted_out_finds_encrypted(db: &Db) {
    encrypted_book(db, "Dune").await;
    assert_eq!(finds!(OptedOutBook, BookOut, db, "Dune"), (true, true));
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_out_at_the_attribute_level_can_find_encrypted_data,
    opted_out_finds_encrypted
);

async fn opted_in_finds_unencrypted(db: &Db) {
    unencrypted_book(db, "Dune").await;
    assert_eq!(finds!(OptedInBook, BookIn, db, "Dune"), (true, true));
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_in_at_the_attribute_level_can_find_unencrypted_data,
    opted_in_finds_unencrypted
);

async fn opted_in_finds_encrypted(db: &Db) {
    encrypted_book(db, "Dune").await;
    assert_eq!(finds!(OptedInBook, BookIn, db, "Dune"), (true, true));
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_in_at_the_attribute_level_can_find_encrypted_data,
    opted_in_finds_encrypted
);

async fn cfg_off_opted_in_finds_unencrypted(db: &Db) {
    unencrypted_book(db, "Dune").await;
    assert_eq!(
        finds!(OptedInCfgOffBook, BookInCfgOff, db, "Dune"),
        (true, true)
    );
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_config_is_disabled_but_support_unencrypted_data_is_opted_in_at_an_attribute_level_can_find_unencrypted_data,
    cfg_off_opted_in_finds_unencrypted
);

async fn cfg_off_opted_in_finds_encrypted(db: &Db) {
    encrypted_book(db, "Dune").await;
    assert_eq!(
        finds!(OptedInCfgOffBook, BookInCfgOff, db, "Dune"),
        (true, true)
    );
}
both!(
    encryption__extended_deterministic_queries__test_if_support_unencrypted_data_config_is_disabled_but_support_unencrypted_data_is_opted_in_at_an_attribute_level_can_find_encrypted_data,
    cfg_off_opted_in_finds_encrypted
);

#[model(table_name = "er_queries_listener_books")]
pub struct ListenerBook {
    pub id: Id<ListenerBook>,
    pub isbn: Option<Encrypted<BookDet>>,
}

static DECLARED: std::sync::Mutex<Vec<(&'static str, &'static str)>> =
    std::sync::Mutex::new(Vec::new());

/// A listener hears each encrypted column of a model once, when the model is
/// registered.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole body on purpose"
)]
#[test]
fn encryption__configurable__test_can_add_listeners_that_will_get_invoked_when_declaring_encrypted_attributes(
) {
    loco_orm::encryption::on_encrypted_attribute_declared(|table, attribute| {
        DECLARED.lock().unwrap().push((table, attribute));
    });
    loco_orm::encryption::declare_encrypted_attributes::<ListenerBook>();
    loco_orm::encryption::declare_encrypted_attributes::<ListenerBook>();
    let heard = DECLARED.lock().unwrap();
    let mine: Vec<_> = heard
        .iter()
        .filter(|(t, _)| *t == "er_queries_listener_books")
        .collect();
    assert_eq!(mine, vec![&("er_queries_listener_books", "isbn")]);
}

#[model(table_name = "er_queries_outer_books")]
pub struct OuterBook {
    pub id: Id<OuterBook>,
    pub isbn: Option<Encrypted<BookDet>>,
}

#[model(table_name = "er_queries_inner_books")]
pub struct InnerBook {
    pub id: Id<InnerBook>,
    pub isbn: Option<Encrypted<BookDet>>,
}

/// A listener may use another model with encrypted columns: no lock is held while it runs.
#[test]
fn a_listener_may_use_another_encrypted_model() {
    static INNER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        loco_orm::encryption::on_encrypted_attribute_declared(|table, _| match table {
            "er_queries_outer_books" => {
                loco_orm::encryption::declare_encrypted_attributes::<InnerBook>();
            }
            "er_queries_inner_books" => {
                INNER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            _ => {}
        });
        loco_orm::encryption::declare_encrypted_attributes::<OuterBook>();
        done.send(()).unwrap();
    });
    wait.recv_timeout(std::time::Duration::from_secs(20))
        .expect("the listener waits for a lock its caller holds");
    assert_eq!(INNER.load(std::sync::atomic::Ordering::SeqCst), 1);
}
// ---- string attribute names -----------------------------------------------------

/// `UnencryptedBook.create! "name" => "Dune"; EncryptedBook.find_by("name" => "Dune")`: the name
/// is a string, resolved to the typed column at run time, and finds the clear-text row through
/// the column's deterministic scheme.
async fn string_attribute_names_where(db: &Db) {
    unencrypted_book(db, "Dune").await;
    let cond = EncryptedBook::where_attribute("name", "Dune").unwrap();
    assert!(EncryptedBook::filter(cond)
        .first()
        .on(db)
        .await
        .unwrap()
        .is_some());
    encrypted_book(db, "Arrakis").await;
    let cond = EncryptedBook::where_attribute("name", "Arrakis").unwrap();
    assert!(EncryptedBook::filter(cond)
        .first()
        .on(db)
        .await
        .unwrap()
        .is_some());
    let cond = EncryptedBook::where_attribute("name", "Absent").unwrap();
    assert!(EncryptedBook::filter(cond)
        .first()
        .on(db)
        .await
        .unwrap()
        .is_none());
}
both!(
    encryption__extended_deterministic_queries__test_works_well_with_string_attribute_names_where,
    string_attribute_names_where
);

/// An unknown name is a typed error and sends no SQL; a plain column takes the value as is; the
/// downcased scheme folds the value like the typed column.
async fn string_attribute_name_errors(db: &Db) {
    let Err(e) = EncryptedBook::where_attribute("nope", "Dune") else {
        panic!("an unknown attribute name must be an error");
    };
    assert!(
        matches!(&e, Error::UnknownAttribute { model: "EncryptedBook", name } if name == "nope")
    );
    assert_eq!(e.to_string(), "unknown attribute 'nope' for EncryptedBook.");
    let Err(e) = EncryptedBook::where_attribute("id", "1") else {
        panic!("a non-text column takes no string value");
    };
    assert!(matches!(e, Error::Configuration(_)));
    unencrypted_book(db, "Dune").await;
    let cond = UnencryptedBook::where_attribute("name", "Dune").unwrap();
    assert_eq!(
        UnencryptedBook::filter(cond).count().on(db).await.unwrap(),
        1
    );
    DowncaseBook::new()
        .set(DowncaseBook::name, Some(Encrypted::new("Frank")))
        .create()
        .on(db)
        .await
        .unwrap();
    let cond = DowncaseBook::where_attribute("name", "FRANK").unwrap();
    assert!(DowncaseBook::filter(cond)
        .first()
        .on(db)
        .await
        .unwrap()
        .is_some());
}
both!(
    string_attribute_name_errors_and_plain_columns,
    string_attribute_name_errors
);

// ---- extend_queries ------------------------------------------------------------------------

static EXTENDING: OnceLock<Encryptor> = OnceLock::new();
pub struct Extending;
impl Scheme for Extending {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: strict_12345,
            deterministic: true,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        EXTENDING.get_or_init(|| build(true, "d").extend_queries(true))
    }
}
#[model(table_name = "er_queries_books")]
pub struct ExtendingBook {
    pub id: Id<ExtendingBook>,
    pub name: Option<Encrypted<Extending>>,
}

/// `eq` and `in_list` find every stored form, `ne` does not, and a created row takes the value of the condition.
async fn extending(db: &Db) {
    let old = strict_12345().encrypt("Dune", true).unwrap();
    for stored in ["Dune", &old, "Emma"] {
        unencrypted_book(db, stored).await;
    }
    let found = async |cond| ExtendingBook::filter(cond).count().on(db).await.unwrap();
    assert_eq!(found(ExtendingBook::name.eq("Dune")).await, 2);
    assert_eq!(found(ExtendingBook::name.in_list(["Dune"])).await, 2);
    assert_eq!(
        found(ExtendingBook::name.in_list(["Dune", "Emma"])).await,
        3
    );
    assert_eq!(found(ExtendingBook::name.ne("Dune")).await, 3);

    let two = ExtendingBook::filter(ExtendingBook::name.in_list(["Dune", "Emma"]));
    assert!(two.scope_for_create().is_empty());
    for _ in 0..2 {
        let query = ExtendingBook::filter(ExtendingBook::name.eq("Solaris"));
        let (book, _) = query
            .first_or_create(ExtendingBook::new())
            .on(db)
            .await
            .unwrap();
        assert_eq!(book.name.as_ref().unwrap().0, "Solaris");
        assert!(book.encrypted_attribute("name"));
        assert!(!book.encrypted_attribute("id"));
    }
    assert_eq!(found(ExtendingBook::name.eq("Solaris")).await, 1);
    let clear = ExtendingBook::first().on(db).await.unwrap().unwrap();
    assert!(!clear.encrypted_attribute("name"));
}
both!(extended_queries_match_every_stored_form, extending);
