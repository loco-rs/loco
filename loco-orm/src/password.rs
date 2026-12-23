//! Secure passwords: Rails' `has_secure_password` digest and `authenticate_by`.
//!
//! A digest column is declared `#[column(secure_password)]` (or `secure_password(cost = n)`),
//! which implements [`SecurePassword`] for the column's type. The digest is bcrypt, as Rails'.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::error::{ErrorKind, Result, ValidationErrors};
use crate::exec::Executor;
use crate::expr::IntoCond;
use crate::model::{Column, Keyed, Model};
use crate::query::Query;
use crate::types::Bind;

/// The bcrypt cost of a `#[column(secure_password)]` without a `cost` (Rails' `BCrypt::Engine::DEFAULT_COST`).
pub const DEFAULT_COST: u32 = 12;

/// The lowest cost bcrypt takes (Rails' `BCrypt::Engine::MIN_COST`): what [`set_min_cost`] turns on.
pub const MIN_COST: u32 = 4;

static ENGINE_COST: AtomicU32 = AtomicU32::new(DEFAULT_COST);
static USE_MIN_COST: AtomicBool = AtomicBool::new(false);

/// Make every new digest cost [`MIN_COST`], whatever its column declares (Rails
/// `ActiveModel::SecurePassword.min_cost = true`), to speed up tests. An app booted in the test
/// environment has it on. Process-wide; stored digests keep their cost.
pub fn set_min_cost(on: bool) {
    USE_MIN_COST.store(on, Ordering::Relaxed);
}

/// Whether [`set_min_cost`] is on (Rails `ActiveModel::SecurePassword.min_cost`).
#[must_use]
pub fn min_cost() -> bool {
    USE_MIN_COST.load(Ordering::Relaxed)
}

/// Set the cost of a new digest whose column declares none (Rails `BCrypt::Engine.cost = n`),
/// [`DEFAULT_COST`] until then. Process-wide; a cost bcrypt does not take is moved into `4..=31`.
pub fn set_cost(cost: u32) {
    ENGINE_COST.store(cost.clamp(MIN_COST, 31), Ordering::Relaxed);
}

/// The cost of a new digest whose column declares none (Rails `BCrypt::Engine.cost`).
#[must_use]
pub fn cost() -> u32 {
    ENGINE_COST.load(Ordering::Relaxed)
}

/// The cost of a new digest of `C`: the lowest when [`set_min_cost`] is on, else the declared one,
/// else [`cost`].
fn cost_of<C: SecurePassword>() -> u32 {
    if min_cost() {
        MIN_COST
    } else if C::COST_DECLARED {
        C::COST
    } else {
        cost()
    }
}

/// The longest password bcrypt reads, in bytes. A longer one is a validation error, never
/// silently cut (Rails `validates_length_of :password, maximum: 72`).
pub const MAX_PASSWORD_BYTES: usize = 72;

/// The highest cost `verify` accepts in a stored digest. bcrypt allows 31, which takes minutes
/// per attempt: a digest above this ceiling is refused (no match) rather than computed, so a
/// tampered row cannot stall a login.
pub const MAX_VERIFY_COST: u32 = 16;

/// The digest of `plain` (bcrypt, `$2b$<cost>$..`), or `TooLong` past 72 bytes.
fn hash_plain(plain: &str, cost: u32) -> Option<String> {
    if plain.len() > MAX_PASSWORD_BYTES {
        return None;
    }
    bcrypt::hash(plain, cost).ok()
}

/// Whether `stored` is the bcrypt digest of `plain`. A digest whose cost is above
/// [`MAX_VERIFY_COST`], one that is not bcrypt, and a password over 72 bytes (none was ever
/// stored) never match.
#[must_use]
pub fn verify(stored: &str, plain: &str) -> bool {
    verify_counted(stored, plain, &mut 0)
}

/// [`verify`], adding one to `work` when it computes a bcrypt digest.
fn verify_counted(stored: &str, plain: &str, work: &mut u64) -> bool {
    let mut parts = stored.split('$');
    let cost = match (parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("2a" | "2b" | "2x" | "2y"), Some(cost)) => cost.parse::<u32>().ok(),
        _ => None,
    };
    match cost {
        Some(cost) if cost <= MAX_VERIFY_COST && plain.len() <= MAX_PASSWORD_BYTES => {
            *work += 1;
            bcrypt::verify(plain, stored).unwrap_or(false)
        }
        _ => false,
    }
}

/// A `String` digest column declared `#[column(secure_password)]` (Rails `has_secure_password`).
pub trait SecurePassword: Column<Type = String> {
    /// The bcrypt cost (4 to 31; `secure_password(cost = n)`).
    const COST: u32;

    /// Whether the column declares its cost; one that does not follows [`cost`].
    #[doc(hidden)]
    const COST_DECLARED: bool = true;

    /// The digest of `plain`: the value to write to the column (Rails `password=`).
    ///
    /// # Errors
    /// `TooLong { count: 72 }` on this column when `plain` is over 72 bytes (Rails'
    /// `password` length validation).
    fn digest(self, plain: &str) -> std::result::Result<String, ValidationErrors> {
        hash_plain(plain, cost_of::<Self>()).ok_or_else(|| {
            let mut errors = ValidationErrors::default();
            errors.add_kind(self, ErrorKind::PasswordTooLong);
            errors
        })
    }

    /// The salt of the stored digest, `None` when the digest is blank (Rails `password_salt`).
    fn salt(self, record: &Self::Model) -> Option<String> {
        stored_digest::<Self>(record).and_then(|digest| salt_of(&digest).map(str::to_owned))
    }

    /// Rails `authenticate(password)`: the record when its digest matches, `None` otherwise
    /// (also for a NULL digest).
    fn authenticate<'a>(self, record: &'a Self::Model, plain: &str) -> Option<&'a Self::Model> {
        stored_digest::<Self>(record)
            .is_some_and(|stored| verify(&stored, plain))
            .then_some(record)
    }
}

/// A `#[column(secure_password)]` column that has a reset token (every one, unless it says
/// `reset_token = false`; Rails `has_secure_password reset_token: ..`).
#[loco_orm_macros::terminals]
pub trait ResetsPassword: SecurePassword {
    /// The token's purpose (`password_reset`; `<attribute>_reset`).
    const RESET_NAME: &'static str;

    /// The token's life in seconds (`reset_token(expires_in = secs)`; Rails default 15 minutes).
    const RESET_EXPIRES_IN: u64;

    /// Rails `record.password_reset_token`.
    ///
    /// # Errors
    /// `Error::Configuration` when no message verifier is set.
    fn reset_token(self, record: &Self::Model) -> crate::error::Result<String>
    where
        Self: 'static,
        Self::Model: crate::model::Keyed + crate::model::GeneratesTokens,
        <Self::Model as crate::model::Keyed>::Key: serde::Serialize + serde::de::DeserializeOwned,
    {
        crate::model::GeneratesTokens::generate_token_for::<ResetToken<Self>>(record)
    }

    /// Rails `Model.find_by_password_reset_token(token)`: the record, or `None` for a bad,
    /// expired or superseded token (the password changed).
    fn find_by_reset_token<E: crate::exec::Executor>(
        self,
        token: &str,
        db: &E,
    ) -> impl std::future::Future<Output = crate::error::Result<Option<Self::Model>>> + Send
    where
        Self: 'static,
        Self::Model: crate::model::Keyed + crate::model::GeneratesTokens,
        <Self::Model as crate::model::Keyed>::Key: serde::Serialize + serde::de::DeserializeOwned,
    {
        <Self::Model as crate::model::GeneratesTokens>::__in_find_by_token_for::<ResetToken<Self>, E>(
            token, db,
        )
    }

    /// Rails `Model.find_by_password_reset_token!(token)`.
    fn find_by_reset_token_or_fail<E: crate::exec::Executor>(
        self,
        token: &str,
        db: &E,
    ) -> impl std::future::Future<Output = crate::error::Result<Self::Model>> + Send
    where
        Self: 'static,
        Self::Model: crate::model::Keyed + crate::model::GeneratesTokens,
        <Self::Model as crate::model::Keyed>::Key: serde::Serialize + serde::de::DeserializeOwned,
    {
        <Self::Model as crate::model::GeneratesTokens>::__in_find_by_token_for_or_fail::<
            ResetToken<Self>,
            E,
        >(token, db)
    }
}

/// The password-reset token of a [`ResetsPassword`] column: a signed token that carries the last ten
/// characters of the digest's salt, so changing the password ends it. Also usable as a token
/// purpose: `user.generate_token_for::<ResetToken<User::password_digest>>()`.
pub struct ResetToken<C>(std::marker::PhantomData<fn() -> C>);

#[allow(clippy::type_repetition_in_bounds, reason = "`'static` kept apart")]
impl<C: ResetsPassword> crate::model::TokenFor<C::Model> for ResetToken<C>
where
    C: 'static,
    C::Model: crate::model::Keyed,
{
    const NAME: &'static str = C::RESET_NAME;
    const EXPIRES_IN: Option<std::time::Duration> =
        Some(std::time::Duration::from_secs(C::RESET_EXPIRES_IN));
    type Data = Option<String>;
    fn data(record: &C::Model) -> Option<String> {
        // `password_salt.last(10)`.
        stored_digest::<C>(record).and_then(|d| salt_of(&d)?.get(19..).map(str::to_owned))
    }
}

/// The salt a bcrypt digest starts with: its version, its cost and 22 characters.
fn salt_of(digest: &str) -> Option<&str> {
    digest.get(..29)
}

fn stored_digest<C: Column>(record: &C::Model) -> Option<String> {
    let at = <C::Model as Model>::COLUMNS
        .iter()
        .position(|c| c.name == C::NAME)?;
    match record.__bind_at(at)? {
        Bind::Text(text) => Some(text),
        _ => None,
    }
}

/// A password value: `&str`, `String`, or an `Option` of either. NULL and the empty string are
/// "no password": `authenticate_by` sends no query for them.
pub trait Secret {
    /// The text; `None` for NULL or empty.
    fn secret(&self) -> Option<String>;
}

impl Secret for &str {
    fn secret(&self) -> Option<String> {
        (!self.is_empty()).then(|| (*self).to_owned())
    }
}

impl Secret for String {
    fn secret(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.clone())
    }
}

impl<T: Secret> Secret for Option<T> {
    fn secret(&self) -> Option<String> {
        self.as_ref().and_then(Secret::secret)
    }
}

/// The passwords `authenticate_by` checks; build with [`password`] and [`Passwords::and`].
#[derive(Clone, Debug)]
pub struct Passwords<M: Model> {
    /// `(column position, cost, password)`.
    checks: Vec<(usize, u32, Option<String>)>,
    _model: std::marker::PhantomData<fn() -> M>,
}

/// One password to check against `column` (Rails `authenticate_by(password: ..)`). At least one is
/// required: `authenticate_by` takes this value, so none does not compile (Rails `ArgumentError`).
#[must_use]
pub fn password<C: SecurePassword>(column: C, secret: impl Secret) -> Passwords<C::Model> {
    Passwords {
        checks: Vec::new(),
        _model: std::marker::PhantomData,
    }
    .and(column, secret)
}

impl<M: Model> Passwords<M> {
    /// Another password that must match too (`recovery_password: ..`).
    #[must_use]
    // The secret is taken by value like `authenticate_by`'s, so a `&str` and a `String` both read alike.
    #[allow(clippy::needless_pass_by_value)]
    pub fn and<C: SecurePassword<Model = M>>(mut self, _column: C, secret: impl Secret) -> Self {
        let at = M::COLUMNS
            .iter()
            .position(|c| c.name == C::NAME)
            .unwrap_or(0);
        self.checks.push((at, cost_of::<C>(), secret.secret()));
        self
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S> Query<M, S, ()> {
    /// Rails `authenticate_by`: the record the conditions find whose every password matches.
    /// A NULL or empty password answers `None` without a query. A record that is not found
    /// still costs one digest, so the time does not tell whether it exists.
    ///
    /// # Errors
    /// The read failed.
    pub async fn authenticate_by<C, I, E>(
        self,
        conditions: C,
        passwords: Passwords<M>,
        db: &E,
    ) -> Result<Option<M>>
    where
        C: IntoCond<S, I>,
        E: Executor,
    {
        if passwords
            .checks
            .iter()
            .any(|(_, _, secret)| secret.is_none())
        {
            return Ok(None);
        }
        let Some(record) = self.__in_find_by(conditions, db).await? else {
            dummy_digests(&passwords.checks);
            return Ok(None);
        };
        let (all, _work) = verify_all(&passwords.checks, |at| record.__bind_at(at));
        Ok(all.then_some(record))
    }
}

/// The digests a login for a record that is not found still computes, one per password, so the
/// time does not tell whether the record exists. Returns the number computed.
fn dummy_digests(checks: &[(usize, u32, Option<String>)]) -> u64 {
    let mut work = 0;
    for (_, cost, secret) in checks {
        if let Some(secret) = secret {
            work += 1;
            let _unused = bcrypt::hash(
                secret
                    .get(..MAX_PASSWORD_BYTES.min(secret.len()))
                    .unwrap_or(""),
                *cost,
            );
        }
    }
    work
}

/// Whether every password matches the stored digest at its position, and the number of bcrypt
/// computations made. Rails counts `authenticate` over every password (no short-circuit), so the
/// time does not reveal which password was wrong.
fn verify_all(
    checks: &[(usize, u32, Option<String>)],
    bind_at: impl Fn(usize) -> Option<Bind>,
) -> (bool, u64) {
    let mut work = 0;
    let all = all_checked(checks, |(at, _, secret)| match (bind_at(*at), secret) {
        (Some(Bind::Text(stored)), Some(secret)) => verify_counted(&stored, secret, &mut work),
        _ => false,
    });
    (all, work)
}

/// True when every item passes; runs `check` on all of them (never short-circuits).
fn all_checked<T>(items: &[T], mut check: impl FnMut(&T) -> bool) -> bool {
    items.iter().fold(true, |acc, item| check(item) & acc)
}

/// The values of a write `#[has_secure_password]` reads and adds to: a create's or an update's.
#[doc(hidden)]
pub trait AssignedValues {
    /// The value set for `name`; `None` when it is unset or an expression.
    fn value(&self, name: &str) -> Option<&Bind>;
    /// Where the last value of `name` stands among the assignments.
    fn place(&self, name: &str) -> Option<usize>;
    /// Set `name`, replacing a value set before.
    fn put(&mut self, name: &'static str, value: Bind);
}

impl AssignedValues for Vec<(&'static str, Bind)> {
    fn value(&self, name: &str) -> Option<&Bind> {
        self.iter().rev().find(|(n, _)| *n == name).map(|(_, b)| b)
    }
    fn place(&self, name: &str) -> Option<usize> {
        self.iter().rposition(|(n, _)| *n == name)
    }
    fn put(&mut self, name: &'static str, value: Bind) {
        self.retain(|(n, _)| *n != name);
        self.push((name, value));
    }
}

impl AssignedValues for Vec<(&'static str, crate::ast::Node)> {
    fn value(&self, name: &str) -> Option<&Bind> {
        match self.iter().rev().find(|(n, _)| *n == name) {
            Some((_, crate::ast::Node::Bind(bind))) => Some(bind),
            _ => None,
        }
    }
    fn place(&self, name: &str) -> Option<usize> {
        self.iter().rposition(|(n, _)| *n == name)
    }
    fn put(&mut self, name: &'static str, value: Bind) {
        self.retain(|(n, _)| *n != name);
        self.push((name, crate::ast::Node::Bind(value)));
    }
}

/// Rails' `password=`: the digest of the virtual `attribute` goes to `C`. NULL clears the digest
/// (unless the write names one, as a whole row does), an empty string leaves it alone, and one bcrypt cannot read (over 72 bytes) is left to
/// [`check_password`], which refuses the write.
#[doc(hidden)]
pub fn assign_password<C: SecurePassword, V: AssignedValues>(values: &mut V, attribute: &str) {
    // The later assignment counts: a digest after the password is the password's own, or replaces it.
    if values.place(C::NAME) > values.place(attribute) {
        return;
    }
    let digest = match values.value(attribute) {
        Some(Bind::Text(plain)) if !plain.is_empty() => match hash_plain(plain, cost_of::<C>()) {
            Some(digest) => Bind::Text(digest),
            None => return,
        },
        Some(Bind::Null(logical)) => Bind::Null(*logical),
        _ => return,
    };
    values.put(C::NAME, digest);
}

/// `recovery_password` as Rails' `human_attribute_name` shows it: `Recovery password`.
fn humanized(attribute: &str) -> String {
    let text = attribute.replace('_', " ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The rules `has_secure_password` adds, on the virtual `attribute`:
/// it is there, it is not over 72 bytes, a confirmation that is given matches it, and a challenge
/// that is given is the current password.
#[doc(hidden)]
pub fn check_password<M: Model>(
    draft: &crate::model::Draft<'_, M>,
    errors: &mut ValidationErrors,
    attribute: &str,
) {
    let text = |name: &str| match draft.__effective(name) {
        Some(Bind::Text(text)) => Some(text),
        _ => None,
    };
    let column = format!("{attribute}_digest");
    let digest = text(&column).filter(|d| !d.trim().is_empty());
    let plain = text(&format!("~{attribute}"));
    let too_long = plain.as_ref().is_some_and(|p| p.len() > MAX_PASSWORD_BYTES);
    if digest.is_none() && !too_long {
        errors.add_kind_named(attribute, ErrorKind::Blank);
    }
    if let Some(challenge) = text(&format!("~{attribute}_challenge")) {
        let stored = draft.record().and_then(|record| {
            let at = M::COLUMNS.iter().position(|c| c.name == column)?;
            match record.__bind_at(at)? {
                Bind::Text(stored) => Some(stored),
                _ => None,
            }
        });
        if !stored.is_some_and(|stored| verify(&stored, &challenge)) {
            errors.add_kind_named(&format!("{attribute}_challenge"), ErrorKind::Invalid);
        }
    }
    if too_long {
        errors.add_kind_named(attribute, ErrorKind::PasswordTooLong);
    }
    if let (Some(plain), Some(confirmation)) = (plain, text(&format!("~{attribute}_confirmation")))
        && plain != confirmation
    {
        errors.add_kind_named(
            &format!("{attribute}_confirmation"),
            ErrorKind::Confirmation {
                attribute: humanized(attribute),
            },
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod all_checked_tests {
    use super::all_checked;

    #[test]
    fn checks_every_item_even_after_a_failure() {
        let mut seen = Vec::new();
        let ok = all_checked(&[false, true, true], |v| {
            seen.push(*v);
            *v
        });
        assert!(!ok);
        assert_eq!(seen, vec![false, true, true]);
    }
}

#[cfg(test)]
mod equal_work_tests {
    use super::{dummy_digests, verify_all};
    use crate::types::Bind;

    /// `authenticate_by` costs the same bcrypt work for a record that is found as for one that is
    /// not, wrong passwords included (the property Rails' timing test stands for).
    #[test]
    fn found_and_missing_cost_the_same() {
        let stored = bcrypt::hash("abc123", 4).unwrap_or_default();
        let binds = [Bind::Text(stored.clone()), Bind::Text(stored)];
        for (checks, want) in [
            (vec![(0, 4, Some("abc123".to_owned()))], 1),
            (vec![(0, 4, Some("wrong".to_owned()))], 1),
            (
                vec![
                    (0, 4, Some("wrong".to_owned())),
                    (1, 4, Some("abc123".to_owned())),
                ],
                2,
            ),
        ] {
            assert_eq!(
                verify_all(&checks, |at| binds.get(at).cloned()).1,
                want,
                "found: {checks:?}"
            );
            assert_eq!(dummy_digests(&checks), want, "missing: {checks:?}");
        }
    }
}

/// What an assignment of the virtual `password`, `password_confirmation` and `password_challenge`
/// attributes of Rails' `has_secure_password` carries (`None`: not assigned).
#[derive(Clone, Copy, Debug, Default)]
pub struct PasswordInput<'a> {
    /// `password=`.
    pub password: Option<&'a str>,
    /// `password_confirmation=`.
    pub confirmation: Option<&'a str>,
    /// `password_challenge=`: the current password, asked for before a change.
    pub challenge: Option<&'a str>,
}

/// Rails' `has_secure_password` validations, as `(attribute, message)` pairs in Rails' order.
/// `digest` is the digest the record would be saved with, `digest_was` the stored one:
/// - `password` "can't be blank" when `digest` is missing or empty;
/// - `password_challenge` "is invalid" when a challenge is given and the stored digest does not match it;
/// - `password` "is too long" past 72 bytes;
/// - `password_confirmation` "doesn't match Password" when a confirmation is given and differs.
#[must_use]
pub fn validate_password(
    digest: Option<&str>,
    digest_was: Option<&str>,
    input: PasswordInput<'_>,
) -> Vec<(&'static str, &'static str)> {
    let mut errors = Vec::new();
    if digest.is_none_or(|d| d.trim().is_empty()) {
        errors.push(("password", "can't be blank"));
    }
    if let Some(challenge) = input.challenge
        && !digest_was.is_some_and(|stored| !stored.is_empty() && verify(stored, challenge))
    {
        errors.push(("password_challenge", "is invalid"));
    }
    if input
        .password
        .is_some_and(|p| !p.is_empty() && p.len() > MAX_PASSWORD_BYTES)
    {
        errors.push(("password", "is too long"));
    }
    if let (Some(password), Some(confirmation)) = (input.password, input.confirmation)
        && password != confirmation
    {
        errors.push(("password_confirmation", "doesn't match Password"));
    }
    errors
}

/// A bcrypt digest of `plain` at `cost`, for tests of code that reads stored digests.
///
/// # Panics
/// When bcrypt refuses the cost.
#[doc(hidden)]
#[must_use]
#[allow(
    clippy::expect_used,
    reason = "test helper; bcrypt refuses only a cost outside 4..=31"
)]
pub fn digest_for_tests(plain: &str, cost: u32) -> String {
    bcrypt::hash(plain, cost).expect("bcrypt cost")
}
