//! The digests themselves: making one, checking one in a time that does not depend on what is
//! stored, and the threads that work runs on.

use std::collections::BTreeMap;
use std::str::FromStr as _;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use argon2::password_hash::{
    rand_core::OsRng, Output, PasswordHash, PasswordHasher as _, SaltString,
};
use argon2::{Argon2, Params, Version};
use tokio::sync::Semaphore;

use crate::error::{Error, Result};

/// The longest password bcrypt reads, in bytes. A longer one is a validation error, never
/// silently cut (Rails `validates_length_of :password, maximum: 72`).
pub const MAX_PASSWORD_BYTES: usize = 72;

/// The longest password an argon2id column takes, in bytes. argon2id reads any length; the limit
/// keeps a request from sending megabytes to be hashed.
pub const MAX_ARGON2_PASSWORD_BYTES: usize = 1024;

/// The highest cost `verify` accepts in a stored digest. bcrypt allows 31, which takes minutes
/// per attempt: a digest above this ceiling is refused (no match) rather than computed, so a
/// tampered row cannot stall a login.
pub const MAX_VERIFY_COST: u32 = 16;

/// The most memory (KiB) a stored argon2id digest may ask for, and the most memory times passes:
/// the ceiling [`MAX_VERIFY_COST`] is for bcrypt. OWASP's and RFC 9106's 64 MiB settings fit.
const MAX_ARGON2_MEMORY: u32 = 65_536;
const MAX_ARGON2_WORK: u32 = MAX_ARGON2_MEMORY * 4;
const MAX_ARGON2_LANES: u32 = 16;

/// The work of an argon2id digest made here (OWASP: 19 MiB, 2 passes, 1 lane), in KiB passes.
pub(super) const ARGON2_WORK: u32 = Params::DEFAULT_M_COST * Params::DEFAULT_T_COST;

/// How a `#[column(secure_password)]` column makes its digests. Both kinds are accepted at sign-in
/// whichever is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    /// bcrypt, as Rails: the default. Passwords are 72 bytes at most.
    Bcrypt,
    /// argon2id, a memory-hard hash (19 MiB, 2 passes, 1 lane: OWASP's parameters). Passwords are
    /// 1024 bytes at most.
    Argon2id,
}

impl Algorithm {
    /// The longest password the algorithm takes, in bytes.
    #[must_use]
    pub const fn max_password_bytes(self) -> usize {
        match self {
            Self::Bcrypt => MAX_PASSWORD_BYTES,
            Self::Argon2id => MAX_ARGON2_PASSWORD_BYTES,
        }
    }
}

/// The hash work done: what the tests count in place of time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Work {
    /// bcrypt key expansions, `2^cost` per digest.
    pub bcrypt: u64,
    /// argon2 memory filled, KiB times passes.
    pub argon2: u64,
    /// The digests computed for a password, fillers left out.
    pub digests: u64,
}

/// What a refused check costs: one bcrypt digest at `cost` and one argon2id digest of `argon2`
/// KiB passes, whatever is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Budget {
    pub cost: u32,
    pub argon2: u32,
}

impl Budget {
    /// The budget of a column whose bcrypt cost is `cost`.
    pub(super) const fn of(cost: u32) -> Self {
        Self {
            cost: if cost > MAX_VERIFY_COST {
                MAX_VERIFY_COST
            } else {
                cost
            },
            argon2: ARGON2_WORK,
        }
    }

    fn max(self, other: Self) -> Self {
        Self {
            cost: self.cost.max(other.cost),
            argon2: self.argon2.max(other.argon2),
        }
    }
}

/// The digest of `plain`, or `None` when it is longer than `algorithm` takes.
pub(super) fn hash_plain(plain: &str, algorithm: Algorithm, cost: u32) -> Option<String> {
    if plain.len() > algorithm.max_password_bytes() {
        return None;
    }
    match algorithm {
        Algorithm::Bcrypt => bcrypt::hash(plain, cost).ok(),
        Algorithm::Argon2id => {
            let salt = SaltString::generate(&mut OsRng);
            Argon2::default()
                .hash_password(plain.as_bytes(), &salt)
                .ok()
                .map(|digest| digest.to_string())
        }
    }
}

/// A stored digest that can be computed again.
enum Stored<'a> {
    Bcrypt {
        text: &'a str,
        cost: u32,
    },
    Argon2 {
        params: Params,
        version: Version,
        salt: Vec<u8>,
        output: Output,
    },
}

/// Read a stored digest; `None` for one no password matches: malformed, of another algorithm, or
/// above the ceilings.
fn parse(stored: &str) -> Option<Stored<'_>> {
    if stored.starts_with("$argon2id$") {
        let hash = PasswordHash::new(stored).ok()?;
        let params = Params::try_from(&hash).ok()?;
        let version = match hash.version {
            Some(version) => Version::try_from(version).ok()?,
            None => Version::V0x13,
        };
        let mut salt = [0; 64];
        let salt = hash.salt?.decode_b64(&mut salt).ok()?.to_vec();
        let known = params.m_cost() <= MAX_ARGON2_MEMORY
            && params.p_cost() <= MAX_ARGON2_LANES
            && work_of(&params) <= MAX_ARGON2_WORK
            && salt.len() >= argon2::MIN_SALT_LEN;
        return known.then_some(Stored::Argon2 {
            params,
            version,
            salt,
            output: hash.hash?,
        });
    }
    let cost = bcrypt::HashParts::from_str(stored).ok()?.get_cost();
    (4..=MAX_VERIFY_COST)
        .contains(&cost)
        .then_some(Stored::Bcrypt { text: stored, cost })
}

const fn work_of(params: &Params) -> u32 {
    params.m_cost().saturating_mul(params.t_cost())
}

/// `plain` cut to what `limit` allows, for the digests whose result is not used.
fn cut(plain: &str, limit: usize) -> &[u8] {
    let bytes = plain.as_bytes();
    bytes.get(..limit).unwrap_or(bytes)
}

fn argon2_matches(
    params: Params,
    version: Version,
    salt: &[u8],
    output: &Output,
    plain: &[u8],
) -> bool {
    let mut computed = [0; Output::MAX_LENGTH];
    let Some(computed) = computed.get_mut(..output.len()) else {
        return false;
    };
    Argon2::new(argon2::Algorithm::Argon2id, version, params)
        .hash_password_into(plain, salt, computed)
        .is_ok()
        // `Output` compares in constant time.
        && Output::new(computed).is_ok_and(|computed| computed == *output)
}

/// Whether `stored` is a digest of `plain`, and the work that took.
fn matches(stored: Option<&str>, plain: &str) -> (bool, Work) {
    let mut work = Work::default();
    let matched = match stored.and_then(parse) {
        None => false,
        Some(Stored::Bcrypt { text, cost }) => {
            work.bcrypt = 1 << cost;
            work.digests = 1;
            let same = bcrypt::verify(cut(plain, MAX_PASSWORD_BYTES), text).unwrap_or(false);
            // bcrypt reads 72 bytes: a longer password was never stored, and never matches.
            same && plain.len() <= MAX_PASSWORD_BYTES
        }
        Some(Stored::Argon2 {
            params,
            version,
            salt,
            output,
        }) => {
            work.argon2 = u64::from(work_of(&params));
            work.digests = 1;
            let bytes = cut(plain, MAX_ARGON2_PASSWORD_BYTES);
            argon2_matches(params, version, &salt, &output, bytes)
                && plain.len() <= MAX_ARGON2_PASSWORD_BYTES
        }
    };
    (matched, work)
}

/// [`matches`] without the count.
pub(super) fn verify(stored: &str, plain: &str) -> bool {
    matches(Some(stored), plain).0
}

/// Whether a digest that matched is one a column of `algorithm` replaces at sign-in. Only an
/// argon2id column replaces any: a bcrypt digest, and an argon2id one made with less work.
pub(super) fn outdated(stored: &str, algorithm: Algorithm) -> bool {
    algorithm == Algorithm::Argon2id
        && match parse(stored) {
            Some(Stored::Bcrypt { .. }) => true,
            Some(Stored::Argon2 { params, .. }) => work_of(&params) < ARGON2_WORK,
            None => false,
        }
}

/// Do what `budget` has left after `work`, with the results thrown away. A bcrypt digest of a
/// lower cost is filled up to exactly `2^budget.cost` expansions.
fn fill(work: &mut Work, budget: Budget, plain: &str) {
    let secret = cut(plain, MAX_PASSWORD_BYTES);
    if work.bcrypt == 0 {
        expand(work, budget.cost, secret);
    } else {
        for cost in work.bcrypt.trailing_zeros()..budget.cost {
            expand(work, cost, secret);
        }
    }
    let left = u64::from(budget.argon2).saturating_sub(work.argon2);
    let memory = u32::try_from(left / u64::from(Params::DEFAULT_T_COST)).unwrap_or(0);
    // argon2 cannot fill less than this; so little is not measurable.
    if memory >= Params::MIN_M_COST
        && let Ok(params) = Params::new(memory, Params::DEFAULT_T_COST, 1, None)
    {
        let mut unused = [0; Params::DEFAULT_OUTPUT_LEN];
        let _unused = std::hint::black_box(
            Argon2::new(argon2::Algorithm::Argon2id, Version::V0x13, params).hash_password_into(
                cut(plain, MAX_ARGON2_PASSWORD_BYTES),
                &[0; 16],
                &mut unused,
            ),
        );
        work.argon2 += u64::from(memory) * u64::from(Params::DEFAULT_T_COST);
    }
}

fn expand(work: &mut Work, cost: u32, secret: &[u8]) {
    let _unused = std::hint::black_box(bcrypt::hash_with_salt(secret, cost, [0; 16]));
    work.bcrypt += 1 << cost;
}

/// One password to check: the digest stored for it (`None` when there is no record, or no digest)
/// and what a refusal costs.
#[derive(Clone, Debug)]
pub(super) struct Check {
    pub stored: Option<String>,
    pub plain: String,
    pub budget: Budget,
}

/// Whether every password matches, and the work done per check. When one does not, every check
/// does the whole of its budget, so the time tells neither which was wrong nor whether there was
/// anything to compare with. Rails counts `authenticate` over every password (no short-circuit).
pub(super) fn verify_all(checks: &[Check]) -> (bool, Vec<Work>) {
    let mut works = Vec::with_capacity(checks.len());
    let all = super::all_checked(checks, |check| {
        let (matched, work) = matches(check.stored.as_deref(), &check.plain);
        works.push(work);
        matched
    });
    if !all {
        for (check, work) in checks.iter().zip(&mut works) {
            fill(work, check.budget, &check.plain);
        }
    }
    (all, works)
}

/// The most work a stored digest of each column has asked for: a refusal costs that much from
/// then on, so a table with digests above the column's own setting does not stand out.
static SEEN: Mutex<BTreeMap<(&'static str, usize), Budget>> = Mutex::new(BTreeMap::new());

/// What a refusal costs on the column at `at` of `table`, `stored` counted in.
pub(super) fn budget(table: &'static str, at: usize, cost: u32, stored: Option<&str>) -> Budget {
    let asked = match stored.and_then(parse) {
        Some(Stored::Bcrypt { cost, .. }) => Budget { cost, argon2: 0 },
        Some(Stored::Argon2 { params, .. }) => Budget {
            cost: 0,
            argon2: work_of(&params),
        },
        None => Budget { cost: 0, argon2: 0 },
    };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let entry = seen.entry((table, at)).or_insert_with(|| Budget::of(cost));
    let budget = entry.max(asked);
    *entry = budget;
    drop(seen);
    budget
}

/// One permit per core: more digests at once would take 19 MiB each and finish no sooner.
static PERMITS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| {
    Arc::new(Semaphore::new(
        std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
    ))
});

/// Run hash work on the blocking pool, no more than one per core at once. The permit goes with
/// the work, so a request that is dropped does not let another start before it ends.
///
/// # Errors
/// The runtime is shutting down.
pub(super) async fn off_the_workers<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    let stopped =
        |_| Error::Configuration("the runtime stopped before a password was hashed".into());
    let permit = Arc::clone(&PERMITS)
        .acquire_owned()
        .await
        .map_err(|_| Error::Configuration("password hashing has stopped".into()))?;
    let done = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await;
    match done {
        Ok(value) => Ok(value),
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(error) => Err(stopped(error)),
    }
}
