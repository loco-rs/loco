//! The digests themselves: making one, checking one in a time that does not depend on what is
//! stored, and the threads that work runs on.

use std::any::Any;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::str::FromStr as _;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use argon2::password_hash::{rand_core::OsRng, Output, ParamsString, PasswordHash, SaltString};
use argon2::{Argon2, Block, Params, Version};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio::time::Instant;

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
            let mut raw = [0; 64];
            let raw = salt.decode_b64(&mut raw).ok()?;
            let params = Params::default();
            let mut digest = [0; Params::DEFAULT_OUTPUT_LEN];
            let shown = ParamsString::try_from(&params).ok()?;
            if !argon2_into(params, Version::V0x13, raw, plain.as_bytes(), &mut digest) {
                return None;
            }
            let text = PasswordHash {
                algorithm: argon2::ARGON2ID_IDENT,
                version: Some(Version::V0x13.into()),
                params: shown,
                salt: Some(salt.as_salt()),
                hash: Some(Output::new(&digest).ok()?),
            };
            Some(text.to_string())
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

/// The size, in blocks of 1 KiB, a digest's memory reserves at least; what it does not use is never
/// touched. glibc gives a block above 32 MiB its own mapping, so freeing it always returns it to
/// the system. A smaller one stays in the heap of the thread that asked for it.
const RESERVED_BLOCKS: usize = 33 * 1024;

/// How long after the last digest its memory is kept for the next one.
pub(super) const KEPT_FOR: Duration = Duration::from_secs(5);

/// The memory of argon2id digests that are done, for the next ones: as many as run at once, and
/// freed when none has run for [`KEPT_FOR`]. A digest that has to ask for its memory takes a
/// quarter longer.
#[derive(Default)]
pub(super) struct Memory {
    free: Vec<Vec<Block>>,
    used: Option<Instant>,
    /// Whether a task waits to free it.
    ending: bool,
}

/// The [`Memory`] every digest shares.
static MEMORY: Mutex<Memory> = Mutex::new(Memory::new());

impl Memory {
    pub(super) const fn new() -> Self {
        Self {
            free: Vec::new(),
            used: None,
            ending: false,
        }
    }

    pub(super) fn take(shared: &Mutex<Self>, blocks: usize) -> Vec<Block> {
        let kept = locked(shared).free.pop();
        let mut memory = kept.unwrap_or_else(|| Vec::with_capacity(blocks.max(RESERVED_BLOCKS)));
        if memory.len() < blocks {
            memory.resize(blocks, Block::default());
        }
        memory
    }

    pub(super) fn give_back(shared: &'static Mutex<Self>, memory: Vec<Block>) {
        // Without a runtime nothing could free it later.
        let Ok(runtime) = Handle::try_current() else {
            return;
        };
        // A digest that asked for more than ours is rare: its memory goes back to the system.
        if memory.len() > Params::DEFAULT_M_COST as usize {
            return;
        }
        let mut kept = locked(shared);
        if kept.free.len() < running() {
            kept.free.push(memory);
        }
        kept.used = Some(Instant::now());
        let ending = std::mem::replace(&mut kept.ending, true);
        drop(kept);
        if !ending {
            let end = EndOfMemory(shared);
            runtime.spawn(async move { end.when_quiet().await });
        }
    }

    #[cfg(test)]
    pub(super) fn kept(shared: &Mutex<Self>) -> usize {
        locked(shared).free.len()
    }
}

fn locked(shared: &Mutex<Memory>) -> MutexGuard<'_, Memory> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Frees the kept memory when dropped: after the quiet time, or with the runtime.
struct EndOfMemory(&'static Mutex<Memory>);

impl EndOfMemory {
    async fn when_quiet(self) {
        loop {
            tokio::time::sleep(KEPT_FOR).await;
            if locked(self.0)
                .used
                .is_none_or(|used| used.elapsed() >= KEPT_FOR)
            {
                return;
            }
        }
    }
}

impl Drop for EndOfMemory {
    fn drop(&mut self) {
        let freed = std::mem::take(&mut *locked(self.0));
        drop(freed);
    }
}

/// argon2id of `plain` into `out`, and whether that worked.
fn argon2_into(
    params: Params,
    version: Version,
    salt: &[u8],
    plain: &[u8],
    out: &mut [u8],
) -> bool {
    let mut memory = Memory::take(&MEMORY, params.block_count());
    let done = Argon2::new(argon2::Algorithm::Argon2id, version, params)
        .hash_password_into_with_memory(plain, salt, out, &mut memory)
        .is_ok();
    Memory::give_back(&MEMORY, memory);
    done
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
    argon2_into(params, version, salt, plain, computed)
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
        let _unused = std::hint::black_box(argon2_into(
            params,
            Version::V0x13,
            &[0; 16],
            cut(plain, MAX_ARGON2_PASSWORD_BYTES),
            &mut unused,
        ));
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

/// How many digests run at once: half the cores, so that a wave of sign-ins leaves the other half
/// to the rest of the app, and no more than 8 (8 x 19 MiB).
fn running() -> usize {
    static RUNNING: LazyLock<usize> = LazyLock::new(|| {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        (cores / 2).clamp(1, 8)
    });
    *RUNNING
}

/// How many callers may wait for their turn: Puma's backlog.
const WAITING: usize = 1024;

/// Where hash work waits its turn: a few digests at once, a limited number of callers waiting, and
/// an error at once for the rest.
pub(super) struct Gate {
    running: Arc<Semaphore>,
    /// One place per caller, running or waiting.
    places: Arc<Semaphore>,
    waiting: usize,
}

impl Gate {
    pub(super) fn new(running: usize, waiting: usize) -> Self {
        Self {
            running: Arc::new(Semaphore::new(running)),
            places: Arc::new(Semaphore::new(running + waiting)),
            waiting,
        }
    }

    #[cfg(test)]
    pub(super) fn is_full(&self) -> bool {
        self.places.available_permits() == 0
    }

    /// As many callers may wait as connections wait for Puma, the server of a Rails app: a rush of
    /// sign-ins takes its turn, and only a flood is refused.
    fn of_this_machine() -> Self {
        Self::new(running(), WAITING)
    }

    /// Run `work` on the blocking pool when its turn comes. Its permits go with it, so a request
    /// that is dropped does not let another start before the work ends.
    pub(super) async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T> {
        let done = self.turn(Box::new(move || Box::new(work()))).await?;
        Ok(*done.downcast().expect("the work gives a `T`"))
    }

    /// [`Gate::run`] for work of any type, so that an app compiles none of it.
    fn turn(&self, work: Turn) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + '_>> {
        Box::pin(async move {
            let place = Arc::clone(&self.places).try_acquire_owned().map_err(|_| {
                Error::PasswordQueueFull {
                    waiting: self.waiting,
                }
            })?;
            let permit = Arc::clone(&self.running)
                .acquire_owned()
                .await
                .map_err(|_| Error::Configuration("password hashing has stopped".into()))?;
            let done = tokio::task::spawn_blocking(move || {
                let _permits = (permit, place);
                work()
            })
            .await;
            match done {
                Ok(value) => Ok(value),
                Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
                Err(_) => Err(Error::Configuration(
                    "the runtime stopped before a password was hashed".into(),
                )),
            }
        })
    }
}

/// Hash work, and what it gave.
type Turn = Box<dyn FnOnce() -> Done + Send>;
type Done = Box<dyn Any + Send>;

static GATE: LazyLock<Gate> = LazyLock::new(Gate::of_this_machine);

/// Run hash work on the blocking pool, in turn ([`Gate`]).
///
/// # Errors
/// `PasswordQueueFull` when too many callers wait already; the runtime is shutting down.
pub(super) async fn off_the_workers<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    GATE.run(work).await
}
