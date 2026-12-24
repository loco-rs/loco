//! `encryption_schemes_test.rb`: previous schemes, custom encryptors, the deterministic nature of global previous schemes.
use loco_orm::crypto::{EncryptionError, ErrorKind};
use loco_orm::encryption::{Previous, TextCodec};
use loco_orm::encryption_context::without_encryption;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use loco_orm_conformance::oracle::check_sequence_ids;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::record;
use std::sync::OnceLock;

use super::models::strict;

fn build(plain_ok: bool, det: &str) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "test master key", "deterministic_key": det,
        "key_derivation_salt": super::common::SALT, "support_unencrypted_data": plain_ok,
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}
static LENIENT: OnceLock<Encryptor> = OnceLock::new();
static STRICT_12345: OnceLock<Encryptor> = OnceLock::new();
fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| build(true, "test deterministic key"))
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

/// `encrypts :name, previous: { deterministic: true }` with unencrypted data refused.
pub struct Prev;
impl Scheme for Prev {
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
/// `encrypts :name, encryptor: TestEncryptor.new("2" => "3"), previous: { encryptor: TestEncryptor.new("1" => "2") }`.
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
/// Global previous schemes that are custom encryptors; unencrypted data refused.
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
/// `encrypts :name, deterministic: true, downcase: false` over deterministic previous schemes (fixed by default).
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

macro_rules! author {
    ($model:ident, $scheme:ty) => {
        #[model(table_name = "authors")]
        pub struct $model {
            pub id: Id<$model>,
            pub name: Encrypted<$scheme>,
        }
    };
}
author!(PrevAuthor, Prev);
author!(Author1, Custom1);
author!(Author2, Custom2);
author!(StrictAuthor, GlobalStrict);
author!(LenientAuthor, GlobalLenient);
author!(MixedAuthor, Mixed);
author!(FloatingAuthor, Floating);

/// An author with every column of the table, so that the trace can be compared with the whole record.
#[model(table_name = "authors")]
pub struct FixedAuthor {
    pub id: Id<FixedAuthor>,
    pub name: Encrypted<Fixed>,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<String>,
}

#[model(table_name = "authors")]
pub struct RawAuthor {
    pub id: Id<RawAuthor>,
    pub name: String,
}

async fn stored(tx: &Transaction<'_>, id: i64) -> String {
    RawAuthor::find(Id::new(id)).on(tx).await.unwrap().name
}

/// A read that fails to decrypt: `Errors::Decryption` (a column that does not decode).
#[allow(
    clippy::needless_pass_by_value,
    reason = "every caller passes a temporary it no longer needs"
)]
fn decryption<T>(key: &str, r: Result<T, loco_orm::error::Error>) {
    let got = matches!(r, Err(loco_orm::error::Error::Decode { .. })).then_some("decryption");
    check_raised(key, "ActiveRecord::Encryption::Errors::Decryption", got);
}

#[tokio::test]
async fn encryption__encryption_schemes__test_can_decrypt_encrypted_value_encrypted_with_a_different_encryption_scheme(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = PrevAuthor::new()
        .set(PrevAuthor::name, Encrypted::new("david"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The old scheme was deterministic: that is how `previous.first.serialize("dhh")` stores it.
    let old = strict().encrypt("dhh", true).unwrap();
    RawAuthor::find(Id::new(*author.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(RawAuthor::name, old)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L11",
        &PrevAuthor::find(author.id).on(&tx).await.unwrap().name.0,
    );
    check(
        "L12",
        &Encrypted::<Prev>::encrypted(&stored(&tx, *author.id.get()).await),
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_when_defining_previous_encryption_schemes_you_still_get_decryption_errors_when_using_invalid_clear_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = without_encryption(async {
        PrevAuthor::new()
            .set(PrevAuthor::name, Encrypted::new("unencrypted author"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    decryption("L20", PrevAuthor::find(author.id).on(&tx).await);
}

#[tokio::test]
async fn encryption__encryption_schemes__test_use_a_custom_encryptor() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = Author1::new()
        .set(Author1::name, Encrypted::new("1"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L27",
        &Author1::find(author.id).on(&tx).await.unwrap().name.0,
    );
    check_held(
        "L28",
        &["assert"],
        Encrypted::<Custom1>::encrypted(&stored(&tx, *author.id.get()).await),
    );
}

async fn find_by_2(tx: &Transaction<'_>, plain: &str) -> Option<Author2> {
    Author2::filter(Author2::name.in_list(Encrypted::<Custom2>::candidates(plain)))
        .first()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn encryption__encryption_schemes__test_support_previous_contexts() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = Author2::new()
        .set(Author2::name, Encrypted::new("2"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id = *author.id.get();
    check(
        "L35",
        &Author2::find(author.id).on(&tx).await.unwrap().name.0,
    );
    check_held(
        "L36",
        &["assert_equal"],
        find_by_2(&tx, "2").await.map(|a| a.id) == Some(author.id),
    );
    check_held(
        "L37",
        &["assert"],
        Encrypted::<Custom2>::encrypted(&stored(&tx, id).await),
    );
    RawAuthor::find(Id::new(id))
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(RawAuthor::name, "1".to_owned())
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L40",
        &Author2::find(author.id).on(&tx).await.unwrap().name.0,
    );
    check_held(
        "L41",
        &["assert_equal"],
        find_by_2(&tx, "1").await.map(|a| a.id) == Some(author.id),
    );
    check(
        "L42",
        &Encrypted::<Custom2>::encrypted(&stored(&tx, id).await),
    );
}

/// `without_encryption { create name: previous_type.serialize(..) }`.
async fn store_plain_strict(tx: &Transaction<'_>, text: &str) -> StrictAuthor {
    without_encryption(async {
        StrictAuthor::new()
            .set(StrictAuthor::name, Encrypted::new(text))
            .create()
            .on(tx)
            .await
            .unwrap()
    })
    .await
}

#[tokio::test]
async fn encryption__encryption_schemes__test_use_global_previous_schemes_to_decrypt_data_encrypted_with_previous_schemes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check(
        "L49",
        &i64::try_from(Encrypted::<GlobalStrict>::previous_scheme_count()).unwrap(),
    );
    let made = store_plain_strict(&tx, &M01.encrypt("1").unwrap()).await;
    check(
        "L55",
        &StrictAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
    let made = store_plain_strict(&tx, &M12.encrypt("2").unwrap()).await;
    check(
        "L60",
        &StrictAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_use_global_previous_schemes_to_decrypt_data_encrypted_with_previous_schemes_with_unencrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check(
        "L67",
        &i64::try_from(Encrypted::<GlobalLenient>::previous_scheme_count()).unwrap(),
    );
    for (line, text) in [
        ("L73", M01.encrypt("1").unwrap()),
        ("L78", M12.encrypt("2").unwrap()),
    ] {
        let made = without_encryption(async {
            LenientAuthor::new()
                .set(LenientAuthor::name, Encrypted::new(text))
                .create()
                .on(&tx)
                .await
                .unwrap()
        })
        .await;
        check(
            line,
            &LenientAuthor::find(made.id).on(&tx).await.unwrap().name.0,
        );
    }
}

#[tokio::test]
async fn encryption__encryption_schemes__test_returns_ciphertext_all_the_previous_schemes_fail_to_decrypt_and_support_for_unencrypted_data_is_on(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = without_encryption(async {
        LenientAuthor::new()
            .set(LenientAuthor::name, Encrypted::new("some ciphertext"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check(
        "L89",
        &LenientAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_raise_decryption_error_when_all_the_previous_schemes_fail_to_decrypt(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = store_plain_strict(&tx, "some invalid ciphertext").await;
    decryption("L100", StrictAuthor::find(made.id).on(&tx).await);
}

#[tokio::test]
async fn encryption__encryption_schemes__test_deterministic_encryption_is_fixed_by_default_it_will_always_use_the_oldest_scheme_to_encrypt_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = FixedAuthor::new()
        .set(FixedAuthor::name, Encrypted::new("STEPHEN KING"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L117",
        &FixedAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_don_t_use_global_previous_schemes_with_a_different_deterministic_nature(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = MixedAuthor::new()
        .set(MixedAuthor::name, Encrypted::new("STEPHEN KING"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L132",
        &MixedAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_deterministic_encryption_will_use_the_newest_encryption_scheme_to_encrypt_data_when_setting_it_to_fixed_false(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = FloatingAuthor::new()
        .set(FloatingAuthor::name, Encrypted::new("STEPHEN KING"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L147",
        &FloatingAuthor::find(made.id).on(&tx).await.unwrap().name.0,
    );
}

#[tokio::test]
async fn encryption__encryption_schemes__test_use_global_previous_schemes_when_performing_queries()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = FixedAuthor::new()
        .set(FixedAuthor::name, Encrypted::new("STEPHEN KING"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    for (line, q) in [("L162", "STEPHEN KING"), ("L163", "stephen king")] {
        let found =
            FixedAuthor::filter(FixedAuthor::name.in_list(Encrypted::<Fixed>::candidates(q)))
                .first()
                .on(&tx)
                .await
                .unwrap();
        let found = found.filter(|author| author.id == made.id);
        // `attributes` holds the clear text there; the row here holds what is stored.
        let attributes = found.map(|author| {
            let mut row = record(&author);
            row["attributes"]["name"] = author.name.0.clone().into();
            row
        });
        check_sequence_ids(line, &attributes, "id");
    }
}

#[tokio::test]
async fn encryption__encryption_schemes__test_don_t_use_global_previous_schemes_with_a_different_deterministic_nature_when_performing_queries(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = MixedAuthor::new()
        .set(MixedAuthor::name, Encrypted::new("STEPHEN KING"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let find = |q: &'static str| {
        let tx = &tx;
        async move {
            MixedAuthor::filter(MixedAuthor::name.in_list(Encrypted::<Mixed>::candidates(q)))
                .first()
                .on(tx)
                .await
                .unwrap()
        }
    };
    check_held(
        "L178",
        &["assert_equal"],
        find("STEPHEN KING").await.map(|a| a.id) == Some(made.id),
    );
    check("L179", &find("stephen king").await.map(|a| *a.id.get()));
}
