//! `secure_password_test.rb`.

use base64::Engine as _;
use loco_orm::error::ValidationErrors;
use loco_orm::password;
use loco_orm::write::Build;
use loco_orm::{raw, MessageVerifiers, ResetsPassword, SecurePassword as _};
use loco_orm_conformance::oracle::{check_held, check_pair_equal, unchecked};
use loco_orm_conformance::prelude::*;

/// `models/user.rb`.
#[model]
#[has_secure_password]
#[has_secure_password(recovery_password, validations = false)]
pub struct User {
    pub id: Id<User>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[transient]
    pub password_called: Option<i32>,
}

/// The anonymous `Visitor` with an `untracked` password: a digest without dirty tracking.
#[model(table_name = "visitors")]
#[has_secure_password(validations = false)]
#[has_secure_password(untracked)]
pub struct ValidatableVisitor {
    pub id: Id<ValidatableVisitor>,
    pub password_digest: Option<String>,
    pub untracked_digest: Option<String>,
}

/// `models/pilot.rb`.
#[model]
#[has_secure_password]
pub struct Pilot {
    pub id: Id<Pilot>,
    pub password_digest: Option<String>,
}

/// `models/slow_pilot.rb`.
#[model]
#[has_secure_password(reset_token(expires_in = 3600))]
pub struct SlowPilot {
    pub id: Id<SlowPilot>,
    pub password_digest: Option<String>,
}

/// `setup`: the lowest cost, "used only to speed up tests"; `teardown` puts back what was set.
struct Setup {
    min_cost: bool,
    cost: u32,
    _cx: Cx,
}

impl Setup {
    async fn new() -> Self {
        let cx = Cx::active_model().await;
        let setup = Self {
            min_cost: password::min_cost(),
            cost: password::cost(),
            _cx: cx,
        };
        password::set_min_cost(true);
        setup
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        password::set_min_cost(self.min_cost);
        password::set_cost(self.cost);
    }
}

/// A user as it is loaded, with this digest.
fn user_with(password_digest: Option<String>) -> User {
    User {
        id: Id::new(1),
        password_digest,
        recovery_password_digest: None,
        password: None,
        password_confirmation: None,
        password_challenge: None,
        recovery_password: None,
        recovery_password_confirmation: None,
        recovery_password_challenge: None,
        password_called: None,
    }
}

/// "Simulate loading an existing user from the DB".
fn existing_user() -> User {
    user_with(Some(User::password_digest.digest("password").unwrap()))
}

/// The record a new user is once its attributes are assigned.
fn record(new: &Build<User>) -> User {
    let mut user = user_with(new.attribute(User::password_digest));
    user.recovery_password_digest = new.attribute(User::recovery_password_digest);
    user
}

/// `User#password=`, which counts its calls and then assigns.
fn assign_counted(user: Build<User>, password: &str) -> Build<User> {
    let called = user.attribute(User::password_called).unwrap_or(0) + 1;
    user.set(User::password_called, called)
        .set(User::password, password)
}

/// The cost a bcrypt digest names.
fn cost_of(digest: &str) -> i64 {
    digest.split('$').nth(2).unwrap().parse().unwrap()
}

type Validated = Result<(), ValidationErrors>;

fn valid(key: &str, got: &Validated) {
    check_errors(key, got);
    check(key, &got.is_ok());
}

/// `assert_not valid?`, then the count and the messages on `attribute`.
fn invalid<C: loco_orm::error::ErrorKey>(lines: [&str; 3], got: &Validated, attribute: C) {
    valid(lines[0], got);
    let errors = got.as_ref().unwrap_err();
    check(lines[1], &errors.len());
    check(lines[2], &errors.on(attribute).to_vec());
}

#[tokio::test]
async fn am__secure_password__test_automatically_include_activemodel_validations_when_validations_are_enabled(
) {
    let _setup = Setup::new().await;
    // `valid?` is there, and runs the password's rules.
    let user = User::new();
    check_held("L31", &["assert_respond_to"], user.validate().is_err());
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validations_and_valid_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "password")
        .set(User::password_confirmation, "password");
    valid("L42", &user.validate());

    let user = user
        .set(User::password, "a".repeat(72))
        .set(User::password_confirmation, "a".repeat(72));
    valid("L47", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_a_spaces_only_password() {
    let _setup = Setup::new().await;
    let user = User::new().set(User::password, " ".repeat(72));
    valid("L52", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_a_blank_password() {
    let _setup = Setup::new().await;
    let user = User::new().set(User::password, "");
    invalid(["L57", "L58", "L59"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_a_nil_password() {
    let _setup = Setup::new().await;
    let user = User::new().set(User::password, None::<String>);
    invalid(["L64", "L65", "L66"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_password_length_greater_than_72_characters(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "a".repeat(73))
        .set(User::password_confirmation, "a".repeat(73));
    invalid(["L72", "L73", "L74"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_password_byte_size_greater_than_72_bytes(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, format!("{}a", "あ".repeat(24)))
        .set(User::password_confirmation, format!("{}a", "あ".repeat(24)));
    invalid(["L82", "L83", "L84"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_a_blank_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "password")
        .set(User::password_confirmation, "");
    invalid(
        ["L90", "L91", "L92"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_a_nil_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "password")
        .set(User::password_confirmation, None::<String>);
    valid("L98", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_and_an_incorrect_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "password")
        .set(User::password_confirmation, "something else");
    invalid(
        ["L104", "L105", "L106"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_create_a_new_user_with_validation_a_spaces_only_password_and_an_incorrect_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, " ")
        .set(User::password_confirmation, "something else");
    invalid(
        ["L112", "L113", "L114"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_resetting_password_to_nil_clears_the_password_cache() {
    let _setup = Setup::new().await;
    let user = User::new()
        .set(User::password, "password")
        .set(User::password, None::<String>);
    check("L120", &user.attribute(User::password));
}

#[tokio::test]
async fn am__secure_password__test_update_an_existing_user_with_validation_and_no_change_in_password(
) {
    let _setup = Setup::new().await;
    valid("L124", &existing_user().change().validate());
}

#[tokio::test]
async fn am__secure_password__test_update_an_existing_user_with_validations_and_valid_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "password")
        .set(User::password_confirmation, "password");
    valid("L131", &user.validate());

    let user = user
        .set(User::password, "a".repeat(72))
        .set(User::password_confirmation, "a".repeat(72));
    valid("L136", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_blank_password()
{
    let _setup = Setup::new().await;
    let user = existing_user().change().set(User::password, "");
    valid("L141", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_spaces_only_password(
) {
    let _setup = Setup::new().await;
    let user = user_with(None).change().set(User::password, " ".repeat(72));
    valid("L146", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_blank_password_and_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "")
        .set(User::password_confirmation, "");
    valid("L152", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_nil_password() {
    let _setup = Setup::new().await;
    let user = existing_user().change().set(User::password, None::<String>);
    invalid(["L157", "L158", "L159"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_password_length_greater_than_72(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "a".repeat(73))
        .set(User::password_confirmation, "a".repeat(73));
    invalid(["L165", "L166", "L167"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_blank_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "password")
        .set(User::password_confirmation, "");
    invalid(
        ["L173", "L174", "L175"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_nil_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "password")
        .set(User::password_confirmation, None::<String>);
    valid("L181", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_an_incorrect_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "password")
        .set(User::password_confirmation, "something else");
    invalid(
        ["L187", "L188", "L189"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_a_spaces_only_password_and_an_incorrect_password_confirmation(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, " ")
        .set(User::password_confirmation, "something else");
    invalid(
        ["L195", "L196", "L197"],
        &user.validate(),
        User::password_confirmation,
    );
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_correct_password_challenge(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "new password")
        .set(User::password_challenge, "password");
    valid("L203", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_nil_password_challenge(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "new password")
        .set(User::password_challenge, None::<String>);
    valid("L209", &user.validate());
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_blank_password_challenge(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "new password")
        .set(User::password_challenge, "");
    invalid(
        ["L215", "L216", "L217"],
        &user.validate(),
        User::password_challenge,
    );
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_an_incorrect_password_challenge(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password, "new password")
        .set(User::password_challenge, "new password");
    invalid(
        ["L223", "L224", "L225"],
        &user.validate(),
        User::password_challenge,
    );
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_blank_password_digest(
) {
    let _setup = Setup::new().await;
    let user = existing_user().change().set(User::password_digest, "");
    invalid(["L243", "L244", "L245"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_updating_an_existing_user_with_validation_and_a_nil_password_digest(
) {
    let _setup = Setup::new().await;
    let user = existing_user()
        .change()
        .set(User::password_digest, None::<String>);
    invalid(["L250", "L251", "L252"], &user.validate(), User::password);
}

#[tokio::test]
async fn am__secure_password__test_updating_a_user_without_dirty_tracking_and_a_correct_password_challenge(
) {
    let _setup = Setup::new().await;
    // Nothing knows the digest from before the assignment, so no challenge can match it.
    let visitor = ValidatableVisitor::new().set(ValidatableVisitor::untracked, "password");
    valid("L235", &visitor.validate());

    let visitor = visitor.set(ValidatableVisitor::untracked_challenge, "password");
    // Rails cannot build this error's message: the anonymous class has no name to translate with.
    check("L238", &visitor.validate().is_ok());
}

#[tokio::test]
async fn am__secure_password__test_setting_a_blank_password_should_not_change_an_existing_password()
{
    let _setup = Setup::new().await;
    let user = existing_user().change().set(User::password, "");
    let user = user_with(user.attribute(User::password_digest));
    check("L257", &user.authenticate("password"));
}

#[tokio::test]
async fn am__secure_password__test_setting_a_nil_password_should_clear_an_existing_password() {
    let _setup = Setup::new().await;
    let change = existing_user().change().set(User::password, None::<String>);
    let user = user_with(change.attribute(User::password_digest));
    check("L262", &user.password_digest);
}

#[tokio::test]
async fn am__secure_password__test_override_secure_password_attribute() {
    // There is no writer of the model to override: the count is kept by a function around `set`, and a
    // plain `set` is not counted.
    let _setup = Setup::new().await;
    // Rust has no `super` into a generated writer: the counting one is a function around it.
    let user = User::new();
    check("L266", &user.attribute(User::password_called));

    let user = assign_counted(user, "secret");
    check("L270", &user.attribute(User::password));
    check("L271", &user.attribute(User::password_called));

    let user = assign_counted(user, "terces");
    check("L275", &user.attribute(User::password));
    check("L276", &user.attribute(User::password_called));
}

#[tokio::test]
async fn am__secure_password__test_authenticate() {
    let _setup = Setup::new().await;
    let user = record(
        &User::new()
            .set(User::password, "secret")
            .set(User::recovery_password, "42password"),
    );
    // The digests are salted, so the records are compared with each other.
    let is_user = |found: Option<&User>| found.is_some_and(|found| std::ptr::eq(found, &user));

    check("L283", &user.authenticate("wrong"));
    let found = User::password_digest.authenticate(&user, "secret");
    check_held("L284", &["assert_equal"], is_user(found));

    check("L286", &user.authenticate_password("wrong"));
    check_held(
        "L287",
        &["assert_equal"],
        user.authenticate_password("secret"),
    );

    check("L289", &user.authenticate_recovery_password("wrong"));
    let found = User::recovery_password_digest.authenticate(&user, "42password");
    check_held("L290", &["assert_equal"], is_user(found));
}

#[tokio::test]
async fn am__secure_password__test_authenticate_should_return_false_and_not_raise_when_password_digest_is_blank(
) {
    let _setup = Setup::new().await;
    let user = user_with(Some(" ".into()));
    check("L295", &user.authenticate(" "));
}

#[tokio::test]
async fn am__secure_password__test_password_salt() {
    let _setup = Setup::new().await;
    let user = record(&User::new().set(User::password, "secret"));
    // `$2b$04$` and 22 characters: what `BCrypt::Password#salt` reads off the digest.
    let digest = user.password_digest.clone().unwrap();
    let salt = digest.get(..29).map(str::to_owned);
    check_pair_equal("L300", &salt, &user.password_salt());
}

#[tokio::test]
async fn am__secure_password__test_password_salt_should_return_nil_when_password_is_nil() {
    let _setup = Setup::new().await;
    let user = record(&User::new().set(User::password, None::<String>));
    check("L305", &user.password_salt());
}

#[tokio::test]
async fn am__secure_password__test_password_salt_should_return_nil_when_password_digest_is_nil() {
    let _setup = Setup::new().await;
    let user = record(&User::new().set(User::password_digest, None::<String>));
    check("L310", &user.password_salt());
}

/// `user.password = "secret"; user.password_digest.cost`.
fn new_digest_cost() -> i64 {
    let user = User::new().set(User::password, "secret");
    cost_of(&user.attribute(User::password_digest).unwrap())
}

#[tokio::test]
async fn am__secure_password__test_password_digest_cost_defaults_to_bcrypt_default_cost_when_min_cost_is_false(
) {
    let _setup = Setup::new().await;
    password::set_min_cost(false);
    check("L317", &new_digest_cost());
}

#[tokio::test]
async fn am__secure_password__test_password_digest_cost_honors_bcrypt_cost_attribute_when_min_cost_is_false(
) {
    let _setup = Setup::new().await;
    password::set_min_cost(false);
    password::set_cost(5);
    check("L326", &new_digest_cost());
}

#[tokio::test]
async fn am__secure_password__test_password_digest_cost_can_be_set_to_bcrypt_min_cost_to_speed_up_tests(
) {
    let _setup = Setup::new().await;
    password::set_min_cost(true);
    check("L335", &new_digest_cost());
}

/// What Rails' stub of `generate_token_for` answers, read from a real token: its purpose, and the
/// lifetime that is a part of it.
fn purpose_of(token: &str) -> String {
    let message = token.split("--").next().unwrap();
    let message = base64::prelude::BASE64_URL_SAFE_NO_PAD
        .decode(message.trim_end_matches('='))
        .unwrap();
    let message: serde_json::Value = serde_json::from_slice(&message).unwrap();
    let purpose = message["_rails"]["pur"].as_str().unwrap();
    let mut parts = purpose.split('\n').skip(1);
    let (name, seconds) = (parts.next().unwrap(), parts.next().unwrap());
    format!("{name}-token-{seconds}")
}

#[tokio::test]
async fn am__secure_password__test_password_reset_token() {
    let _setup = Setup::new().await;
    MessageVerifiers::new("secret").unwrap().install();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE pilots (id INTEGER PRIMARY KEY, password_digest TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let pilot = Pilot::new().set(Pilot::password, "secret");
    let pilot = pilot.create().on(&db).await.unwrap();
    let token = pilot.password_reset_token().unwrap();
    unchecked("L339", &["refute"], "Rails' test asks `nil`, not a person");
    check("L340", &purpose_of(&token));
    // Rails' stub finder answers a text with the purpose and the token; here the finders look for the row.
    let found = Pilot::find_by_password_reset_token(&token).on(&db).await;
    let is_pilot = found.unwrap().is_some_and(|found| found.id == pilot.id);
    check_held("L342", &["assert_equal"], is_pilot);
    let found = Pilot::find_by_password_reset_token_or_fail(&token)
        .on(&db)
        .await;
    check_held("L343", &["assert_equal"], found.unwrap().id == pilot.id);
}

#[tokio::test]
async fn am__secure_password__test_password_reset_token_duration() {
    let _setup = Setup::new().await;
    MessageVerifiers::new("secret").unwrap().install();
    let pilot = SlowPilot {
        id: Id::new(1),
        password_digest: Some(password::digest_for_tests("secret", 4)),
        password: None,
        password_confirmation: None,
        password_challenge: None,
    };
    check("L347", &purpose_of(&pilot.password_reset_token().unwrap()));
    check("L348", &pilot.password_reset_token_expires_in());
}
