//! Secure passwords: Rails' `has_secure_password` digest and `authenticate_by`.
//!
//! A digest column is declared `#[column(secure_password)]`, which implements [`SecurePassword`]
//! for the column's type. The digest is bcrypt, as Rails', or argon2id with
//! `secure_password(algorithm = argon2id)`; a stored digest of either kind is accepted.
//!
//! Passwords are compared byte for byte, as in Rails: `é` typed as one character and as `e` with
//! an accent are two different passwords.

mod hashing;

pub use hashing::{Algorithm, MAX_ARGON2_PASSWORD_BYTES, MAX_PASSWORD_BYTES, MAX_VERIFY_COST};

use crate::ast::{BinOp, Node, UpdateAst};
use crate::error::{ErrorKind, Result, ValidationErrors};
use crate::exec::Executor;
use crate::expr::IntoCond;
use crate::model::{Column, Keyed, Model};
use crate::query::Query;
use crate::types::Bind;
use hashing::{hash_plain, Check};

/// The bcrypt cost of a `#[column(secure_password)]` without a `cost` (Rails' `BCrypt::Engine::DEFAULT_COST`).
pub const DEFAULT_COST: u32 = 12;

/// Whether `stored` is a bcrypt or argon2id digest of `plain`. Any other text, a digest that asks
/// for more work than a sign-in may take (bcrypt above [`MAX_VERIFY_COST`]), and a password longer
/// than the digest's algorithm takes never match. The time depends on the digest:
/// `authenticate_by` is the one that takes as long whatever is stored.
#[must_use]
pub fn verify(stored: &str, plain: &str) -> bool {
    hashing::verify(stored, plain)
}

/// A `String` digest column declared `#[column(secure_password)]` (Rails `has_secure_password`).
pub trait SecurePassword: Column<Type = String> {
    /// The bcrypt cost (4 to 31; `secure_password(cost = n)`). An argon2id column has one too:
    /// a refused sign-in spends that much on bcrypt, because the column may hold bcrypt digests.
    const COST: u32;

    /// How new digests are made (`secure_password(algorithm = argon2id)`).
    const ALGORITHM: Algorithm = Algorithm::Bcrypt;

    /// The digest of `plain`: the value to write to the column (Rails `password=`). It is made on
    /// the calling thread and takes tens to hundreds of milliseconds.
    ///
    /// # Errors
    /// `TooLong` on this column when `plain` is over the algorithm's limit: 72 bytes for bcrypt
    /// (Rails' `password` length validation), 1024 for argon2id.
    fn digest(self, plain: &str) -> std::result::Result<String, ValidationErrors> {
        hash_plain(plain, Self::ALGORITHM, Self::COST).ok_or_else(|| {
            let mut errors = ValidationErrors::default();
            errors.add_kind(
                self,
                ErrorKind::TooLong {
                    count: Self::ALGORITHM.max_password_bytes(),
                },
            );
            errors
        })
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
/// characters of the digest's salt, so changing the password ends it (and so does a sign-in that
/// replaces a bcrypt digest by an argon2id one). Also usable as a token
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
        stored_digest::<C>(record).and_then(|d| salt_end(&d).map(str::to_owned))
    }
}

/// Rails' `password_salt.last(10)`. The salt is the first 29 characters of a bcrypt digest, and
/// the fifth part of an argon2id one (`$argon2id$v=19$m=..,t=..,p=..$salt$hash`).
fn salt_end(digest: &str) -> Option<&str> {
    if digest.starts_with("$argon2id$") {
        let salt = digest.rsplit('$').nth(1)?;
        return salt.get(salt.len().checked_sub(10)?..);
    }
    digest.get(19..29)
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

/// One password to check against the column at `at`.
#[derive(Clone)]
struct Asked {
    at: usize,
    column: &'static str,
    cost: u32,
    algorithm: Algorithm,
    secret: Option<String>,
}

/// The password is left out, so a logged value does not hold it.
impl std::fmt::Debug for Asked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Asked")
            .field("column", &self.column)
            .field("cost", &self.cost)
            .field("algorithm", &self.algorithm)
            .finish_non_exhaustive()
    }
}

/// The passwords `authenticate_by` checks; build with [`password`] and [`Passwords::and`].
#[derive(Clone, Debug)]
pub struct Passwords<M: Model> {
    checks: Vec<Asked>,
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
        self.checks.push(Asked {
            at,
            column: C::NAME,
            cost: C::COST,
            algorithm: C::ALGORITHM,
            secret: secret.secret(),
        });
        self
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S> Query<M, S, ()> {
    /// Rails `authenticate_by`: the record the conditions find whose every password matches.
    /// A NULL or empty password answers `None` without a query. Every other refusal costs the same
    /// hash work: a record that is not found, a wrong or overlong password, a digest that is
    /// missing, malformed or of another algorithm. The hashing runs on tokio's blocking pool, a few
    /// digests at once, and holds no connection.
    ///
    /// A bcrypt digest in an argon2id column is replaced by an argon2id one when its password
    /// matches; the record returned holds the new digest. `updated_at` stays, and no callback runs.
    ///
    /// # Errors
    /// The read failed; `PasswordQueueFull` when too many passwords wait to be hashed already.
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
        let asked = passwords.checks;
        if asked.iter().any(|asked| asked.secret.is_none()) {
            return Ok(None);
        }
        let record = self.__in_find_by(conditions, db).await?;
        let checks = checks::<M>(record.as_ref(), &asked);
        let algorithms: Vec<Algorithm> = asked.iter().map(|asked| asked.algorithm).collect();
        let (all, fresh) = hashing::off_the_workers(move || {
            let (all, _work) = hashing::verify_all(&checks);
            let fresh = if all {
                checks.iter().zip(algorithms).map(replacement).collect()
            } else {
                Vec::new()
            };
            (all, fresh)
        })
        .await?;
        let Some(record) = record.filter(|_| all) else {
            return Ok(None);
        };
        let replaced: Vec<Replaced> = asked
            .iter()
            .zip(fresh)
            .filter_map(|(asked, fresh)| fresh.map(|(old, new)| (asked.column, old, new)))
            .collect();
        if replaced.is_empty() || db.__preventing_writes() {
            return Ok(Some(record));
        }
        Ok(Some(store_replaced(record, replaced, db).await))
    }
}

/// The digests to check `asked` against: the record's, or none when there is no record.
fn checks<M: Model>(record: Option<&M>, asked: &[Asked]) -> Vec<Check> {
    asked
        .iter()
        .map(|asked| {
            let stored = match record.and_then(|record| record.__bind_at(asked.at)) {
                Some(Bind::Text(stored)) => Some(stored),
                _ => None,
            };
            Check {
                budget: hashing::budget(M::TABLE, asked.at, asked.cost, stored.as_deref()),
                stored,
                plain: asked.secret.clone().unwrap_or_default(),
            }
        })
        .collect()
}

/// `(column, the digest that matched, the one to store in its place)`.
type Replaced = (&'static str, String, String);

/// The digest that matched and a new one, when the column wants a stronger one.
fn replacement((check, algorithm): (&Check, Algorithm)) -> Option<(String, String)> {
    let old = check.stored.as_deref()?;
    if !hashing::outdated(old, algorithm) {
        return None;
    }
    let new = hash_plain(&check.plain, algorithm, check.budget.cost)?;
    Some((old.to_owned(), new))
}

/// Store the new digests where the old ones still are: a password changed since the read stays.
/// The password was right, so a write that fails (a replica, a read-only database) is logged and
/// the sign-in goes on.
async fn store_replaced<M: Keyed, E: Executor>(record: M, replaced: Vec<Replaced>, db: &E) -> M {
    let mut filter = crate::model::row_filter::<M>(&record);
    let mut binds = Vec::with_capacity(replaced.len());
    for (column, old, new) in replaced {
        filter = filter.binary(
            BinOp::And,
            Node::column(M::TABLE, column).binary(BinOp::Eq, Node::Bind(Bind::Text(old))),
        );
        binds.push((column, Bind::Text(new)));
    }
    let update = UpdateAst {
        table: M::TABLE,
        sets: binds
            .iter()
            .map(|(column, bind)| (*column, Node::Bind(bind.clone())))
            .collect(),
        filter: Some(filter),
        returning: Vec::new(),
    };
    let written = match crate::render::update(&update, db.dialect()) {
        Ok(statement) => db.__execute(statement).await,
        Err(error) => Err(error),
    };
    match written {
        Ok(1) => record.__with_binds(&binds),
        Ok(_) => record,
        Err(error) => {
            tracing::warn!(
                table = M::TABLE,
                error = %error,
                "a password digest could not be replaced by a stronger one"
            );
            record
        }
    }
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
    /// Set `name`, replacing a value set before.
    fn put(&mut self, name: &'static str, value: Bind);
    /// Where the value of `name` stands: a later one was set later.
    fn position(&self, name: &str) -> Option<usize>;
}

impl AssignedValues for Vec<(&'static str, Bind)> {
    fn value(&self, name: &str) -> Option<&Bind> {
        self.iter().rev().find(|(n, _)| *n == name).map(|(_, b)| b)
    }
    fn put(&mut self, name: &'static str, value: Bind) {
        self.retain(|(n, _)| *n != name);
        self.push((name, value));
    }
    fn position(&self, name: &str) -> Option<usize> {
        self.iter().rposition(|(n, _)| *n == name)
    }
}

impl AssignedValues for Vec<(&'static str, Node)> {
    fn value(&self, name: &str) -> Option<&Bind> {
        match self.iter().rev().find(|(n, _)| *n == name) {
            Some((_, Node::Bind(bind))) => Some(bind),
            _ => None,
        }
    }
    fn put(&mut self, name: &'static str, value: Bind) {
        self.retain(|(n, _)| *n != name);
        self.push((name, Node::Bind(value)));
    }
    fn position(&self, name: &str) -> Option<usize> {
        self.iter().rposition(|(n, _)| *n == name)
    }
}

/// Rails' `password=`: the digest of the virtual `attribute` goes to `C`. NULL clears the digest
/// (unless the write names one, as a whole row does), an empty string leaves it alone, and one
/// longer than the column takes is left to [`check_password`], which refuses the write. Without
/// `make` a password is left for [`settled`] to hash. Nothing happens to values that are settled.
#[doc(hidden)]
pub fn assign_password<C: SecurePassword, V: AssignedValues>(
    values: &mut V,
    attribute: &str,
    make: bool,
) {
    let hashed = values.position(HASHED);
    if hashed.is_some() && !newer(values, attribute, HASHED) {
        return;
    }
    let digest = match values.value(attribute) {
        Some(Bind::Text(plain)) if !plain.is_empty() => {
            if !make {
                return;
            }
            match hash_plain(plain, C::ALGORITHM, C::COST) {
                Some(digest) => Bind::Text(digest),
                None => return,
            }
        }
        // Beside the marker, a digest is one `settled` made of the password this NULL replaces.
        Some(Bind::Null(logical)) if hashed.is_some() || values.value(C::NAME).is_none() => {
            Bind::Null(*logical)
        }
        _ => return,
    };
    values.put(C::NAME, digest);
}

/// Among the values of a write: its passwords are digests already.
pub(crate) const HASHED: &str = "~passwords_hashed";

/// Among the values of an update: the attributes whose challenge was the current password, each
/// between spaces.
const PASSED: &str = "~password_challenges_passed";

/// Whether `values` hold a password whose digest is still to be made.
pub(crate) fn unsettled<M: Model, V: AssignedValues>(values: &V) -> bool {
    let given = |name: &str| matches!(values.value(name), Some(Bind::Text(p)) if !p.is_empty());
    M::PASSWORDS
        .iter()
        .any(|name| given(name) && newer(values, name, HASHED))
}

/// Whether `name` was set after the marker `mark`, or there is no such marker.
fn newer<V: AssignedValues>(values: &V, name: &str, mark: &str) -> bool {
    values
        .position(mark)
        .is_none_or(|marked| values.position(name).is_some_and(|at| at > marked))
}

/// `values` with the digests of their passwords, made on the blocking pool. A write calls this
/// before it takes a connection, so that none waits for the hashing. Values without a password,
/// and values that are settled, come back as they are.
///
/// # Errors
/// As [`hashing::off_the_workers`].
pub(crate) async fn settled<M, V>(mut values: V) -> Result<V>
where
    M: Model,
    V: AssignedValues + Send + 'static,
{
    if !unsettled::<M, V>(&values) {
        return Ok(values);
    }
    Box::pin(hashing::off_the_workers(move || {
        settle_here::<M, V>(&mut values);
        values
    }))
    .await
}

/// [`settled`] for every row of a bulk write, all in one turn.
///
/// # Errors
/// As [`hashing::off_the_workers`].
pub(crate) async fn settled_rows<M, V>(mut rows: Vec<V>) -> Result<Vec<V>>
where
    M: Model,
    V: AssignedValues + Send + 'static,
{
    if !rows.iter().any(unsettled::<M, V>) {
        return Ok(rows);
    }
    Box::pin(hashing::off_the_workers(move || {
        for row in &mut rows {
            settle_here::<M, V>(row);
        }
        rows
    }))
    .await
}

/// [`settled`] on the calling thread, for the code that is not async.
pub(crate) fn settle_here<M: Model, V: AssignedValues>(values: &mut V) {
    if unsettled::<M, V>(values) {
        M::__assigned(values, true);
        values.put(HASHED, Bind::Bool(true));
    }
}

/// [`settled`] for an update of `record`: its password challenges are checked in the same turn.
///
/// # Errors
/// As [`hashing::off_the_workers`].
pub(crate) async fn settled_change<M, V>(record: &M, mut values: V) -> Result<V>
where
    M: Model,
    V: AssignedValues + Send + 'static,
{
    if M::PASSWORDS.is_empty() {
        return Ok(values);
    }
    M::__assigned(&mut values, false);
    let mut challenges = challenges(record, &values);
    if !challenges
        .iter()
        .any(|(attribute, ..)| newer(&values, &format!("~{attribute}_challenge"), PASSED))
    {
        challenges.clear();
    }
    if challenges.is_empty() {
        return settled::<M, V>(values).await;
    }
    Box::pin(hashing::off_the_workers(move || {
        let mut passed = String::from(" ");
        for (attribute, stored, challenge) in challenges {
            if verify(&stored, &challenge) {
                passed.push_str(attribute);
                passed.push(' ');
            }
        }
        values.put(PASSED, Bind::Text(passed));
        settle_here::<M, V>(&mut values);
        values
    }))
    .await
}

/// `(attribute, the stored digest, the challenge)` of each challenge among `values`.
fn challenges<M: Model, V: AssignedValues>(
    record: &M,
    values: &V,
) -> Vec<(&'static str, String, String)> {
    let stored = |attribute: &str| {
        let column = format!("{attribute}_digest");
        let at = M::COLUMNS.iter().position(|c| c.name == column)?;
        match record.__bind_at(at)? {
            Bind::Text(digest) => Some(digest),
            _ => None,
        }
    };
    M::PASSWORDS
        .iter()
        .filter_map(|name| {
            let attribute = name.trim_start_matches('~');
            match values.value(&format!("{name}_challenge"))? {
                Bind::Text(challenge) => Some((attribute, stored(attribute)?, challenge.clone())),
                _ => None,
            }
        })
        .collect()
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
/// it is there, it is no longer than the column takes, a confirmation that is given matches it, and a challenge
/// that is given is the current password.
#[doc(hidden)]
pub fn check_password<C: SecurePassword>(
    draft: &crate::model::Draft<'_, C::Model>,
    errors: &mut ValidationErrors,
    attribute: &str,
) {
    let limit = C::ALGORITHM.max_password_bytes();
    let text = |name: &str| match draft.__effective(name) {
        Some(Bind::Text(text)) => Some(text),
        _ => None,
    };
    let column = format!("{attribute}_digest");
    let digest = text(&column).filter(|d| !d.is_empty());
    let plain = text(&format!("~{attribute}"));
    let too_long = plain.as_ref().is_some_and(|p| p.len() > limit);
    // A password whose digest is still to be made counts: `settled` makes it.
    if digest.is_none() && plain.as_ref().is_none_or(String::is_empty) {
        errors.add_kind_named(attribute, ErrorKind::Blank);
    }
    if let Some(challenge) = text(&format!("~{attribute}_challenge")) {
        let passed = match text(PASSED) {
            Some(passed) => passed.contains(&format!(" {attribute} ")),
            None => draft
                .record()
                .and_then(|record| stored_digest::<C>(record))
                .is_some_and(|stored| verify(&stored, &challenge)),
        };
        if !passed {
            errors.add_kind_named(&format!("{attribute}_challenge"), ErrorKind::Invalid);
        }
    }
    if too_long {
        errors.add_kind_named(attribute, ErrorKind::TooLong { count: limit });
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
mod tests;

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
/// - `password` "is too long" past bcrypt's 72 bytes;
/// - `password_confirmation` "doesn't match Password" when a confirmation is given and differs.
#[must_use]
pub fn validate_password(
    digest: Option<&str>,
    digest_was: Option<&str>,
    input: PasswordInput<'_>,
) -> Vec<(&'static str, &'static str)> {
    let mut errors = Vec::new();
    if digest.is_none_or(str::is_empty) {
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
