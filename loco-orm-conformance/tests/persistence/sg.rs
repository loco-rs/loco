//! Unit SG (D241): `signed_id_test.rb` and `token_for_test.rb`.
//!
//! A test's id is its function name, so the rows of both Rails files live in this one module. The
//! tokens themselves are not compared: their bytes are Loco's own (D241 §1); what the Rails tests
//! assert (what a token finds, what it refuses, when it expires) is checked through the oracle.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::raw::condition;
use loco_orm::{MessageVerifier, MessageVerifiers, Signing};
use loco_orm_conformance::ar::cr::CrOrder;
use loco_orm_conformance::ar::sg::{
    BookTest, KeyedLookup, Lookup, LookupForAYear, Padded, PasswordReset, SgCallbackAccount,
    SgUser, SgUserByToken, SgUserSub, Snapshot, SubLookup, WithMetadata, FROM_CALLBACK, V1, V2,
};
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::{Company, CpkBook, Toy};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["accounts", "toys", "companies", "cpk_orders"];

const MINUTE: Duration = Duration::from_secs(60);

const fn minutes(n: i64) -> chrono::Duration {
    chrono::Duration::minutes(n)
}

async fn account(tx: &Transaction<'_>) -> Account {
    Account::query().first().on(tx).await.unwrap().unwrap()
}

// ---- signed_id_test.rb ---------------------------------------------------------------------

#[tokio::test]
async fn signed_id__test_find_signed_record() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let found = Account::find_signed(&account.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L38", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_on_relation() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account.signed_id().unwrap();
            let everything = Account::filter(condition("1=1"))
                .find_signed(&token)
                .on(&tx)
                .await
                .unwrap();
            check("L42", &everything.as_ref().map(Padded));
            let nothing = Account::filter(condition("1=0"))
                .find_signed(&token)
                .on(&tx)
                .await
                .unwrap();
            check("L44", &nothing.as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let toy = Toy::query().first().on(&tx).await.unwrap().unwrap();
            let found = Toy::find_signed(&toy.signed_id().unwrap()).on(&tx).await;
            check("L48", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_composite_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let order = CrOrder::query().first().on(&tx).await.unwrap().unwrap();
            let found = CrOrder::find_signed(&order.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L52", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_on_relation_with_composite_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let order = CrOrder::query().first().on(&tx).await.unwrap().unwrap();
            let token = order.signed_id().unwrap();
            let everything = CrOrder::filter(condition("1=1"))
                .find_signed(&token)
                .on(&tx)
                .await;
            check("L56", &everything.unwrap());
            let nothing = CrOrder::filter(condition("1=0"))
                .find_signed(&token)
                .on(&tx)
                .await;
            check("L58", &nothing.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_for_single_table_inheritance_sti_models() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            // `Company.first` is a `Firm`; the purpose is the base class's.
            let company = Company::query().first().on(&tx).await.unwrap().unwrap();
            let found = Company::find_signed(&company.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L62", &found.unwrap().as_ref().map(WithMetadata));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let found = Account::find_signed_or_fail(&account.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L73", &Padded(&found.unwrap()));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang_on_relation() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account.signed_id().unwrap();
            let everything = Account::filter(condition("1=1"))
                .find_signed_or_fail(&token)
                .on(&tx)
                .await;
            check("L77", &Padded(&everything.unwrap()));
            let nothing = Account::filter(condition("1=0"))
                .find_signed_or_fail(&token)
                .on(&tx)
                .await;
            check_err("L79", &nothing);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang_with_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let toy = Toy::query().first().on(&tx).await.unwrap().unwrap();
            let found = Toy::find_signed_or_fail(&toy.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L85", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang_with_composite_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let order = CrOrder::query().first().on(&tx).await.unwrap().unwrap();
            let found = CrOrder::find_signed_or_fail(&order.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L89", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang_for_single_table_inheritance_sti_models() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let company = Company::query().first().on(&tx).await.unwrap().unwrap();
            let found = Company::find_signed_or_fail(&company.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L93", &WithMetadata(&found.unwrap()));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_find_record_from_broken_signed_id() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let found = Account::find_signed("this won't find anything")
                .on(&tx)
                .await;
            check("L97", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_within_expiration_duration() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            let found = Account::find_signed(&token).on(&tx).await;
            check("L101", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_find_signed_record_within_expiration_duration() {
    let cx = Cx::travelling(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            cx.travel(minutes(2));
            let found = Account::find_signed(&token).on(&tx).await;
            check("L107", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_find_record_from_that_has_since_been_destroyed() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            account.clone().destroy().on(&tx).await.unwrap();
            let found = Account::find_signed(&token).on(&tx).await;
            check("L113", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_within_expiration_time() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let signing = Signing::new().expires_at(tx.now() + minutes(1));
            let found = Account::find_signed(&account.signed_id_with(signing).unwrap())
                .on(&tx)
                .await;
            check("L117", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_find_signed_record_within_expiration_time() {
    let cx = Cx::travelling(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let signing = Signing::new().expires_at(tx.now() + minutes(1));
            let token = account.signed_id_with(signing).unwrap();
            cx.travel(minutes(2));
            let found = Account::find_signed(&token).on(&tx).await;
            check("L123", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_purpose() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().purpose::<V1>())
                .unwrap();
            let found = Account::find_signed_with(&token, Signing::new().purpose::<V1>())
                .on(&tx)
                .await;
            check("L127", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_find_signed_record_with_purpose() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().purpose::<V1>())
                .unwrap();
            let without = Account::find_signed(&token).on(&tx).await;
            check("L131", &without.unwrap().as_ref().map(Padded));
            let other = Account::find_signed_with(&token, Signing::new().purpose::<V2>())
                .on(&tx)
                .await;
            check("L133", &other.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_finding_record_from_broken_signed_id_raises_on_the_bang() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let found = Account::find_signed_or_fail("this will blow up")
                .on(&tx)
                .await;
            check_err("L137", &found);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_a_bang_within_expiration_duration() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            let found = Account::find_signed_or_fail(&token).on(&tx).await;
            check("L143", &Padded(&found.unwrap()));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_finding_signed_record_outside_expiration_duration_raises_on_the_bang() {
    let cx = Cx::travelling(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            cx.travel(minutes(2));
            let found = Account::find_signed_or_fail(&token).on(&tx).await;
            check_err("L150", &found);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_finding_signed_record_that_has_been_destroyed_raises_on_the_bang() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().expires_in(MINUTE))
                .unwrap();
            account.clone().destroy().on(&tx).await.unwrap();
            let found = Account::find_signed_or_fail(&token).on(&tx).await;
            check_err("L159", &found);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_bang_with_purpose() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().purpose::<V1>())
                .unwrap();
            let found = Account::find_signed_or_fail_with(&token, Signing::new().purpose::<V1>())
                .on(&tx)
                .await;
            check("L165", &Padded(&found.unwrap()));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_find_signed_record_with_bang_with_purpose_raises() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let token = account
                .signed_id_with(Signing::new().purpose::<V1>())
                .unwrap();
            let without = Account::find_signed_or_fail(&token).on(&tx).await;
            check_err("L169", &without);
            let other = Account::find_signed_or_fail_with(&token, Signing::new().purpose::<V2>())
                .on(&tx)
                .await;
            check_err("L173", &other);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_fail_to_work_when_signed_id_verifier_secret_lambda_is_nil() {
    // An empty secret is refused where the verifier is built, so no record can be asked for a signed id
    // with one.
    let _cx = Cx::new(&[]).await;
    // A secret that is not there: Rails' lambda answers `nil` and `signed_id` raises
    // `ArgumentError`; a verifier cannot be built from an empty one.
    check_err("L195", &MessageVerifier::new(""));
}

#[tokio::test]
async fn signed_id__test_signed_id_raises_when_activerecord_message_verifiers_has_not_been_set() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            cx.db().set_message_verifiers(MessageVerifiers::none());
            let refused = account.signed_id();
            // `assert_raises(match: /to use signed IDs/)`: the class, then the message.
            check_held(
                "L211#0",
                &["assert_raises"],
                refused
                    .as_ref()
                    .is_err_and(|e| e.to_string().contains("to use signed IDs")),
            );
            check_err("L211#0", &refused);
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_using_custom_signed_id_verifier() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            // `model_class.signed_id_verifier = MessageVerifier.new("custom secret")`
            let custom = MessageVerifier::new("custom secret").unwrap();
            cx.db().set_message_verifiers(
                MessageVerifiers::new("secret")
                    .unwrap()
                    .for_model::<Account>(custom),
            );
            let found = Account::find_signed(&account.signed_id().unwrap())
                .on(&tx)
                .await;
            check("L218", &found.unwrap().as_ref().map(Padded));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_on_rotation_callback_using_custom_verifier() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let old = MessageVerifier::new("old secret").unwrap();
            cx.db().set_message_verifiers(
                MessageVerifiers::new("secret")
                    .unwrap()
                    .for_model::<Account>(old),
            );
            let old_signed_id = account.signed_id().unwrap();

            let called = Arc::new(AtomicBool::new(false));
            let seen = called.clone();
            let rotated = MessageVerifier::new("new secret")
                .unwrap()
                .on_rotation(move || seen.store(true, Ordering::SeqCst))
                .rotate("old secret")
                .unwrap();
            cx.db().set_message_verifiers(
                MessageVerifiers::new("secret")
                    .unwrap()
                    .for_model::<Account>(rotated),
            );
            if Account::find_signed(&old_signed_id)
                .on(&tx)
                .await
                .unwrap()
                .is_none()
            {
                panic!("the old signed id must still verify through the rotation");
            }
            check("L261", &called.load(Ordering::SeqCst));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_on_rotation_callback_using_find_signed_find_signed() {
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let account = account(&tx).await;
            let old = MessageVerifier::new("old secret").unwrap();
            cx.db().set_message_verifiers(
                MessageVerifiers::new("secret")
                    .unwrap()
                    .for_model::<Account>(old),
            );
            let old_signed_id = account.signed_id().unwrap();
            let rotated = MessageVerifier::new("new secret")
                .unwrap()
                .rotate("old secret")
                .unwrap();
            cx.db().set_message_verifiers(
                MessageVerifiers::new("secret")
                    .unwrap()
                    .for_model::<Account>(rotated),
            );

            let called = Arc::new(AtomicBool::new(false));
            let seen = called.clone();
            let signing = Signing::new().on_rotation(move || seen.store(true, Ordering::SeqCst));
            let found = Account::find_signed_with(&old_signed_id, signing)
                .on(&tx)
                .await
                .unwrap();
            check("L272", &found.as_ref().map(Padded));
            check("L273", &called.load(Ordering::SeqCst));

            called.store(false, Ordering::SeqCst);
            let seen = called.clone();
            let signing = Signing::new().on_rotation(move || seen.store(true, Ordering::SeqCst));
            let found = Account::find_signed_or_fail_with(&old_signed_id, signing)
                .on(&tx)
                .await
                .unwrap();
            check("L276", &Padded(&found));
            check("L277", &called.load(Ordering::SeqCst));
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_can_get_a_signed_id_in_an_after_create() {
    let cx = Cx::new(&[]).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            *FROM_CALLBACK.lock().unwrap() = None;
            SgCallbackAccount::new().create().on(&tx).await.unwrap();
            let token = FROM_CALLBACK.lock().unwrap().clone();
            check_random_set("L287", token.as_deref());
        })
        .await;
}

// ---- token_for_test.rb ---------------------------------------------------------------------

const NO_FIXTURES: &[&str] = &[];

/// `User.create!(password_digest: "$2a$4$#{"x" * 22}#{"y" * 31}")`
fn digest() -> String {
    format!("$2a$4${}{}", "x".repeat(22), "y".repeat(31))
}

struct World {
    user: SgUser,
    lookup_token: String,
    password_reset_token: String,
}

/// The test's `setup`: a user and its `:lookup` and `:password_reset` tokens.
async fn world(tx: &Transaction<'_>) -> World {
    let user = SgUser::new()
        .set(SgUser::password_digest, digest())
        .create()
        .on(tx)
        .await
        .unwrap();
    let user = user.reload().on(tx).await.unwrap();
    let lookup_token = user.generate_token_for::<Lookup>().unwrap();
    let password_reset_token = user.generate_token_for::<PasswordReset>().unwrap();
    World {
        user,
        lookup_token,
        password_reset_token,
    }
}

#[tokio::test]
async fn token_for__test_finds_record_by_token() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let found = SgUser::find_by_token_for::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L37", &found.unwrap());
            let strict = SgUser::find_by_token_for_or_fail::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L38", &strict.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_returns_nil_when_record_is_not_found() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            w.user.clone().destroy().on(&tx).await.unwrap();
            let found = SgUser::find_by_token_for::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L43", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_raises_on_bang_when_record_is_not_found() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            w.user.clone().destroy().on(&tx).await.unwrap();
            let found = SgUser::find_by_token_for_or_fail::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check_err("L48", &found);
        })
        .await;
}

#[tokio::test]
async fn token_for__test_does_not_find_record_when_token_is_invalid() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            world(&tx).await;
            let found = SgUser::find_by_token_for::<Lookup>("bad").on(&tx).await;
            check("L58", &found.unwrap());
            let strict = SgUser::find_by_token_for_or_fail::<Lookup>("bad")
                .on(&tx)
                .await;
            check_err("L59", &strict);
        })
        .await;
}

#[tokio::test]
async fn token_for__test_does_not_find_record_when_token_is_for_a_different_purpose() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let found = SgUser::find_by_token_for::<PasswordReset>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L65", &found.unwrap());
            let strict = SgUser::find_by_token_for_or_fail::<PasswordReset>(&w.lookup_token)
                .on(&tx)
                .await;
            check_err("L66", &strict);
        })
        .await;
}

#[tokio::test]
async fn token_for__test_finds_record_when_token_has_not_expired_and_embedded_data_has_not_changed()
{
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let found = SgUser::find_by_token_for::<PasswordReset>(&w.password_reset_token)
                .on(&tx)
                .await;
            check("L72", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_does_not_find_record_when_token_has_expired() {
    let cx = Cx::travelling(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            cx.travel(chrono::Duration::days(1));
            let found = SgUser::find_by_token_for::<PasswordReset>(&w.password_reset_token)
                .on(&tx)
                .await;
            check("L77", &found.unwrap());
            let strict =
                SgUser::find_by_token_for_or_fail::<PasswordReset>(&w.password_reset_token)
                    .on(&tx)
                    .await;
            check_err("L78", &strict);
        })
        .await;
}

#[tokio::test]
async fn token_for__test_tokens_do_not_expire_by_default() {
    let cx = Cx::travelling(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            // `travel 1000.years`
            cx.travel(chrono::Duration::days(365_000));
            let found = SgUser::find_by_token_for::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L85", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_does_not_find_record_when_expires_in_is_different() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            // `User.generates_token_for :lookup, expires_in: 1.year`: the same name with another lifetime
            // is another marker, and a token carries the lifetime it was made with.
            let found = SgUser::find_by_token_for::<LookupForAYear>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L91", &found.unwrap());
            let fresh = w.user.generate_token_for::<LookupForAYear>().unwrap();
            let found = SgUser::find_by_token_for::<LookupForAYear>(&fresh)
                .on(&tx)
                .await;
            check("L93", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_does_not_find_record_when_embedded_data_is_different() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            // `@user.update!(password: "new password")`: the bcrypt digest a `#[has_secure_password]` model
            // makes of it, whose salt is what the token embeds.
            let new_digest = loco_orm::password::digest_for_tests("new password", 4);
            w.user
                .change()
                .set(SgUser::password_digest, new_digest)
                .update()
                .on(&tx)
                .await
                .unwrap();
            let found = SgUser::find_by_token_for::<PasswordReset>(&w.password_reset_token)
                .on(&tx)
                .await;
            check("L100", &found.unwrap());
            let strict =
                SgUser::find_by_token_for_or_fail::<PasswordReset>(&w.password_reset_token)
                    .on(&tx)
                    .await;
            check_err("L101", &strict);
        })
        .await;
}

#[tokio::test]
async fn token_for__test_supports_json_serializable_embedded_data() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let snapshot_token = w.user.generate_token_for::<Snapshot>().unwrap();
            let found = SgUser::find_by_token_for::<Snapshot>(&snapshot_token)
                .on(&tx)
                .await;
            check("L108", &found.unwrap());
            // `@user.touch(time: @user.updated_at.advance(seconds: 1))`
            let later = w.user.updated_at.unwrap().and_utc() + chrono::Duration::seconds(1);
            w.user.touch_at(later).on(&tx).await.unwrap();
            let found = SgUser::find_by_token_for::<Snapshot>(&snapshot_token)
                .on(&tx)
                .await;
            check("L110", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_finds_record_through_relation() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let found = SgUser::filter(condition("1=1"))
                .find_by_token_for::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L114", &found.unwrap());
            let none = SgUser::filter(condition("1=0"))
                .find_by_token_for::<Lookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L115", &none.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_subclasses_can_redefine_tokens() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            // `Class.new(User) { generates_token_for :lookup }`: a second model over the same table.
            let sub = SgUserSub::find(*w.user.id.get()).on(&tx).await.unwrap();
            let sub_token = sub.generate_token_for::<SubLookup>().unwrap();
            let found = SgUserSub::find_by_token_for::<SubLookup>(&sub_token)
                .on(&tx)
                .await;
            check("L133", &found.unwrap());
            let old = SgUserSub::find_by_token_for::<SubLookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L134", &old.unwrap());
            let parent = SgUser::find_by_token_for::<Lookup>(&sub_token)
                .on(&tx)
                .await;
            check("L135", &parent.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_finds_record_with_a_custom_primary_key() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let w = world(&tx).await;
            let auth_token = w.user.auth_token.clone().unwrap();
            let keyed = SgUserByToken::find(auth_token).on(&tx).await.unwrap();
            let token = keyed.generate_token_for::<KeyedLookup>().unwrap();
            let found = SgUserByToken::find_by_token_for::<KeyedLookup>(&token)
                .on(&tx)
                .await;
            check("L145", &found.unwrap());
            let other = SgUserByToken::find_by_token_for::<KeyedLookup>(&w.lookup_token)
                .on(&tx)
                .await;
            check("L146", &other.unwrap());
        })
        .await;
}

#[tokio::test]
async fn token_for__test_finds_record_with_a_composite_primary_key() {
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            // `Cpk::Book.create!(id: [1, 3], shop_id: 2)`
            let book = CpkBook::new()
                .set(CpkBook::author_id, 1)
                .set(CpkBook::id, 3)
                .set(CpkBook::shop_id, 2)
                .create()
                .on(&tx)
                .await
                .unwrap();
            let token = book.generate_token_for::<BookTest>().unwrap();
            let found = CpkBook::find_by_token_for::<BookTest>(&token).on(&tx).await;
            check("L153", &found.unwrap());
        })
        .await;
}

#[tokio::test]
async fn signed_id__test_when_signed_id_verifier_secret_is_set_signed_id_verifier_uses_legacy_options_by_default(
) {
    // The verifier's options (digest, serializer, `url_safe`) are left out: there is one format, so both
    // sides write the same one.
    let cx = Cx::new(FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            // `model_class.signed_id_verifier_secret = "secret"` (deprecated): the model's verifier signs
            // with that secret. Loco has one token format, the legacy verifier `MessageVerifier.new("secret",
            // digest: "SHA256", serializer: JSON, url_safe: true)` is a second verifier over the same secret.
            let verifiers = MessageVerifiers::new("another secret")
                .unwrap()
                .for_model::<Account>(MessageVerifier::new("secret").unwrap());
            let model = verifiers.signed_id_for::<Account>().unwrap();
            let legacy = MessageVerifier::new("secret").unwrap();
            let now = tx.now();
            let from_model = model.generate("message", None, None).unwrap();
            check(
                "L248",
                &legacy
                    .verify::<String>(&from_model, None, now, None)
                    .unwrap(),
            );
            let from_legacy = legacy.generate("message", None, None).unwrap();
            check(
                "L249",
                &model
                    .verify::<String>(&from_legacy, None, now, None)
                    .unwrap(),
            );
        })
        .await;
}

/// `assert_same ActiveRecord.message_verifiers["active_record/signed_id"], model_class.signed_id_verifier`:
/// a model without its own verifier uses the registry's signed-id verifier, the very same one.
#[tokio::test]
async fn signed_id__test_signed_id_verifier_is_activerecord_message_verifiers_active_record_signed_id_by_default(
) {
    let _cx = Cx::new(&[]).await;
    let verifiers = MessageVerifiers::new("secret").unwrap();
    let registry = verifiers.default_signed_id_verifier().unwrap();
    let model = verifiers.signed_id_for::<Account>().unwrap();
    loco_orm_conformance::oracle::check_passes("L205", Arc::ptr_eq(&registry, &model));
}

/// `signed_id_verifier` as a class attribute: the base's until a model sets its own, which a subclass
/// (here a single-table subtype, `Reply < Topic`) inherits and a sibling base does not.
#[tokio::test]
async fn signed_id__test_signed_id_verifier_behaves_as_class_attribute() {
    use loco_orm::MessageVerifier;
    use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
    use loco_orm_conformance::oracle::check_passes;
    let _cx = Cx::new(&[]).await;
    let verifiers = MessageVerifiers::new("secret").unwrap();
    let base = verifiers.default_signed_id_verifier().unwrap();
    let model = verifiers.signed_id_for::<Topic>().unwrap();
    let subclass = verifiers.signed_id_for::<Reply>().unwrap();
    check_passes("L222", Arc::ptr_eq(&base, &model));
    check_passes("L223", Arc::ptr_eq(&model, &subclass));

    // `model_class.signed_id_verifier = MessageVerifier.new("secret")`
    let verifiers = verifiers.for_model::<Topic>(MessageVerifier::new("secret").unwrap());
    let model = verifiers.signed_id_for::<Topic>().unwrap();
    let subclass = verifiers.signed_id_for::<Reply>().unwrap();
    check_passes("L227", !Arc::ptr_eq(&base, &model));
    check_passes("L228", Arc::ptr_eq(&model, &subclass));
}

/// `:lookup` declared once for a base model and its single-table subtype (Rails: the subclass
/// inherits `generates_token_for`).
#[derive(Clone, Copy, Debug)]
struct FamilyLookup;

impl loco_orm::model::TokenFor<loco_orm_conformance::ar::assoc::t3::Topic> for FamilyLookup {
    const NAME: &'static str = "lookup";
    type Data = ();
    fn data(_record: &loco_orm_conformance::ar::assoc::t3::Topic) {}
}

impl loco_orm::model::TokenFor<loco_orm_conformance::ar::assoc::t3::Reply> for FamilyLookup {
    const NAME: &'static str = "lookup";
    type Data = ();
    fn data(_record: &loco_orm_conformance::ar::assoc::t3::Reply) {}
}

/// `User.find_by_token_for` through a subclass: a token the base class issued is found through its
/// subtype, which answers with a subtype record of the same id.
#[tokio::test]
async fn token_for__test_finds_record_through_subclass() {
    use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
    let cx = Cx::new(NO_FIXTURES).await;
    cx.db()
        .scope(async {
            let tx = cx.tx().await;
            let firm = Reply::new()
                .set(Reply::title, "a reply")
                .create()
                .on(&tx)
                .await
                .unwrap();
            // the same row, read through the base class
            let company = Topic::find(Id::new(*firm.id.get())).on(&tx).await.unwrap();
            let token = company.generate_token_for::<FamilyLookup>().unwrap();
            let found = Reply::find_by_token_for::<FamilyLookup>(&token)
                .on(&tx)
                .await
                .unwrap();
            // `assert_instance_of subclass, subclassed_user`: a `Reply` came back
            loco_orm_conformance::oracle::check_passes("L122", found.is_some());
            // Rails recorded the id as volatile, so the port compares its own two.
            loco_orm_conformance::oracle::check_held(
                "L123",
                &["assert_equal"],
                found.is_some_and(|f| f.id.get() == firm.id.get()),
            );
        })
        .await;
}
