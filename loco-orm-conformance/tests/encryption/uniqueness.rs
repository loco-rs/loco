//! `uniqueness_validations_test.rb` (unit XE, D2400): a uniqueness validation on an encrypted
//! attribute looks the value up under the current scheme, the previous ones and (when the attribute
//! reads clear text) as stored clear text. Models over the conformance schema's `encrypted_books`.
use loco_orm::encryption::Previous;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, Encryptor, Scheme};
use loco_orm_conformance::prelude::*;

use super::record::{lenient, strict, BookDisk};

macro_rules! scheme {
    ($name:ident, $enc:expr $(, $($item:tt)*)?) => {
        pub struct $name;
        impl Scheme for $name {
            fn encryptor() -> &'static Encryptor { $enc }
            $($($item)*)?
        }
    };
}

#[rustfmt::skip]
scheme!(
    Down,
    lenient(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);
// `deterministic: true, support_unencrypted_data: false` while the configuration allows clear text.
#[rustfmt::skip]
scheme!(
    OptOut,
    lenient(),
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
);
// `deterministic: true, support_unencrypted_data: true`.
#[rustfmt::skip]
scheme!(
    OptIn,
    lenient(),
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(true);
);

// `deterministic: true` and `deterministic: true, downcase: true` without support for clear text (the default).
#[rustfmt::skip]
scheme!(Plain, strict(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(
    DownStrict,
    strict(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);

fn old_previous() -> &'static [Previous] {
    static P: [Previous; 1] = [Previous {
        encryptor: strict,
        deterministic: true,
        downcase: true,
    }];
    &P
}
// `encrypts :name, deterministic: true, downcase: false` with `config.previous = [{ downcase: true, deterministic: true }]`.
#[rustfmt::skip]
scheme!(
    Old,
    strict(),
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        old_previous()
    }
);

#[model(table_name = "encrypted_books")]
pub struct DownBook {
    pub id: Id<DownBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<Down>>,
}
/// `EncryptedBookWithDowncaseName`, clear text refused.
#[model(table_name = "encrypted_books")]
pub struct DownStrictBook {
    pub id: Id<DownStrictBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<DownStrict>>,
}
/// `EncryptedBookWithUniquenessValidation`.
#[model(table_name = "encrypted_books")]
pub struct UniqueBook {
    pub id: Id<UniqueBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<Plain>>,
}
#[model(table_name = "encrypted_books")]
pub struct OptOutBook {
    pub id: Id<OptOutBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<OptOut>>,
}
#[model(table_name = "encrypted_books")]
pub struct OptInBook {
    pub id: Id<OptInBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<OptIn>>,
}
#[model(table_name = "encrypted_books")]
pub struct OldBook {
    pub id: Id<OldBook, i32>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<Old>>,
}

async fn plain(tx: &Transaction<'_>, name: &str) {
    BookDisk::new()
        .set(BookDisk::name, Some(name.to_owned()))
        .create()
        .on(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    DownStrictBook::new()
        .set(DownStrictBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let again = DownStrictBook::new()
        .set(DownStrictBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await;
    check_err("L10", &again);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    plain(&tx, "dune").await;
    let again = DownBook::new()
        .set(DownBook::name, Some(Encrypted::new("DUNE")))
        .create()
        .on(&tx)
        .await;
    check_err("L19", &again);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_do_not_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_out_per_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    plain(&tx, "dune").await;
    let made = OptOutBook::new()
        .set(OptOutBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await;
    check_held("L28", &["assert_nothing_raised"], made.is_ok());
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_in_per_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    plain(&tx, "dune").await;
    let again = OptInBook::new()
        .set(OptInBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await;
    check_err("L37", &again);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_using_old_encryption_schemes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    OldBook::new()
        .set(OldBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let again = OldBook::new()
        .set(OldBook::name, Some(Encrypted::new("DUNE")))
        .create()
        .on(&tx)
        .await;
    check_err("L54", &again);
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validation_does_not_revalidate_the_attribute_with_current_encryption_type(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    UniqueBook::new()
        .set(UniqueBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let again = UniqueBook::new()
        .set(UniqueBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&tx)
        .await;
    let errors = match again {
        Err(Error::Validation(e)) => i64::try_from(e.details().count()).unwrap(),
        _ => 0,
    };
    check("L63", &errors);
}
