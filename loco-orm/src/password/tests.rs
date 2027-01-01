//! A sign-in costs the same hash work whatever it is refused for. The work is counted, not timed.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

use super::hashing::{
    self, hash_plain, outdated, verify_all, Algorithm, Budget, Check, Work, ARGON2_WORK,
    MAX_ARGON2_PASSWORD_BYTES, MAX_PASSWORD_BYTES,
};
use super::salt_end;

const COST: u32 = 5;

fn check(stored: Option<&str>, plain: &str) -> Check {
    Check {
        stored: stored.map(str::to_owned),
        plain: plain.to_owned(),
        budget: Budget::of(COST),
    }
}

/// One check's result and work.
fn run(stored: Option<&str>, plain: &str) -> (bool, Work) {
    let (all, works) = verify_all(&[check(stored, plain)]);
    (all, *works.first().unwrap())
}

fn bcrypt(plain: &str, cost: u32) -> String {
    hash_plain(plain, Algorithm::Bcrypt, cost).unwrap()
}

fn argon2id(plain: &str) -> String {
    hash_plain(plain, Algorithm::Argon2id, COST).unwrap()
}

/// An argon2id digest with less work than the ones made here.
fn weak_argon2id(plain: &str, memory: u32, passes: u32) -> String {
    use argon2::password_hash::{PasswordHasher as _, SaltString};
    argon2::Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(memory, passes, 1, None).unwrap(),
    )
    .hash_password(
        plain.as_bytes(),
        &SaltString::from_b64("c29tZXNhbHQ").unwrap(),
    )
    .unwrap()
    .to_string()
}

/// `authenticate_by` computes the same digests for a record that is found as for one that is
/// not, wrong passwords included (the property Rails' timing test stands for).
#[test]
fn found_and_missing_cost_the_same() {
    let stored = bcrypt("abc123", COST);
    for (secrets, right) in [
        (vec!["abc123"], true),
        (vec!["wrong"], false),
        (vec!["wrong", "abc123"], false),
    ] {
        let of = |stored: Option<&str>| {
            verify_all(&secrets.iter().map(|s| check(stored, s)).collect::<Vec<_>>())
        };
        let (found, work) = of(Some(&stored));
        assert_eq!(found, right, "{secrets:?}");
        assert_eq!(work.len(), secrets.len());
        assert!(work
            .iter()
            .all(|work| work.digests == 1 && work.bcrypt == 1 << COST));
        let (missing, dummy) = of(None);
        assert!(!missing);
        let expansions = |works: &[Work]| works.iter().map(|w| w.bcrypt).collect::<Vec<_>>();
        assert_eq!(expansions(&work), expansions(&dummy), "{secrets:?}");
    }
}

#[test]
fn every_refusal_costs_the_same_work() {
    let whole = Work {
        bcrypt: 1 << COST,
        argon2: u64::from(ARGON2_WORK),
        digests: 0,
    };
    let long = "x".repeat(MAX_PASSWORD_BYTES + 1);
    let huge = "é".repeat(MAX_ARGON2_PASSWORD_BYTES);
    let bcrypt_of = |cost| bcrypt("right", cost);
    let stored = [
        ("no record or no digest", None),
        ("empty", Some(String::new())),
        ("not a digest", Some("secret".to_owned())),
        ("cut bcrypt", Some("$2b$05$abc".to_owned())),
        ("bcrypt with a bad salt", Some(format!("$2b$05${}", "!".repeat(53)))),
        ("bcrypt above the ceiling", Some(bcrypt_of(4).replacen("$04$", "$31$", 1))),
        ("cut argon2id", Some("$argon2id$v=19$m=19456,t=2,p=1$abc".to_owned())),
        (
            "argon2id above the ceiling",
            Some(argon2id("right").replacen("m=19456", "m=4000000", 1)),
        ),
        ("argon2i", Some(argon2id("right").replacen("argon2id", "argon2i", 1))),
        ("scrypt", Some("$scrypt$ln=16,r=8,p=1$aM15713r3Xsvxbi31lqr1Q$nFNh2CVHVjNldFVKDHDlm4CbdRSCdEBsjjJxD+iCs5E".to_owned())),
        ("bcrypt", Some(bcrypt_of(COST))),
        ("bcrypt of a lower cost", Some(bcrypt_of(4))),
        ("argon2id", Some(argon2id("right"))),
        ("argon2id with less memory", Some(weak_argon2id("right", 8192, 2))),
        ("argon2id with one pass", Some(weak_argon2id("right", 12_288, 1))),
    ];
    for (what, stored) in &stored {
        for plain in ["wrong", "", &long, &huge] {
            let (matched, work) = run(stored.as_deref(), plain);
            assert!(!matched, "{what}, {} bytes", plain.len());
            assert_eq!(
                Work { digests: 0, ..work },
                whole,
                "{what}, {} bytes",
                plain.len()
            );
        }
    }
}

/// bcrypt ignores what follows 72 bytes: a longer password that starts like the stored one does
/// the work and is refused.
#[test]
fn a_password_over_the_limit_never_matches() {
    let stored = "x".repeat(MAX_PASSWORD_BYTES);
    let (matched, work) = run(Some(&bcrypt(&stored, COST)), &format!("{stored}y"));
    assert!(!matched);
    assert_eq!(work.digests, 1);
    assert!(run(Some(&bcrypt(&stored, COST)), &stored).0);

    assert!(hash_plain(&format!("{stored}y"), Algorithm::Bcrypt, COST).is_none());
    let long = "y".repeat(MAX_ARGON2_PASSWORD_BYTES);
    assert!(run(Some(&argon2id(&long)), &long).0);
    assert!(!run(Some(&argon2id(&long)), &format!("{long}y")).0);
    assert!(hash_plain(&format!("{long}y"), Algorithm::Argon2id, COST).is_none());
}

#[test]
fn both_kinds_match_their_password_and_a_match_is_not_filled_up() {
    let (matched, work) = run(Some(&argon2id("right")), "right");
    assert!(matched);
    assert_eq!((work.bcrypt, work.argon2), (0, u64::from(ARGON2_WORK)));
    let (matched, work) = run(Some(&bcrypt("right", 4)), "right");
    assert!(matched);
    assert_eq!((work.bcrypt, work.argon2), (16, 0));
    assert!(run(Some(&weak_argon2id("right", 8192, 3)), "right").0);
}

/// A digest above the column's own setting raises what every refusal on the column costs.
#[test]
fn a_dearer_digest_raises_the_cost_of_a_refusal() {
    let dear = bcrypt("right", 7);
    assert_eq!(hashing::budget("t_dearer", 0, COST, None).cost, COST);
    let found = hashing::budget("t_dearer", 0, COST, Some(&dear));
    let missing = hashing::budget("t_dearer", 0, COST, None);
    assert_eq!((found, missing.cost), (missing, 7));
    // Another column is not affected, and a digest no sign-in computes raises nothing.
    assert_eq!(hashing::budget("t_dearer", 1, COST, None).cost, COST);
    let refused = dear.replacen("$07$", "$31$", 1);
    assert_eq!(
        hashing::budget("t_dearer", 1, COST, Some(&refused)).cost,
        COST
    );
}

#[test]
fn only_an_argon2id_column_replaces_digests() {
    for (stored, replaced) in [
        (bcrypt("a", 4), true),
        (weak_argon2id("a", 8192, 2), true),
        (argon2id("a"), false),
    ] {
        assert_eq!(outdated(&stored, Algorithm::Argon2id), replaced, "{stored}");
        assert!(!outdated(&stored, Algorithm::Bcrypt), "{stored}");
    }
}

#[test]
fn new_argon2id_digests_have_the_owasp_parameters() {
    let digest = argon2id("a");
    assert!(
        digest.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{digest}"
    );
}

#[test]
fn the_end_of_the_salt_is_read_from_both_kinds() {
    assert_eq!(
        salt_end("$2b$04$abcdefghijklmnopqrstuvHASH"),
        Some("mnopqrstuv")
    );
    assert_eq!(
        salt_end("$argon2id$v=19$m=19456,t=2,p=1$abcdefghijklmnop$HASH"),
        Some("ghijklmnop")
    );
    assert_eq!(salt_end("$argon2id$short"), None);
    assert_eq!(salt_end(""), None);
}

/// No more digests at once than cores, and a caller that gives up does not make room for another
/// while its digest is still being computed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hashing_is_bounded_and_leaves_the_workers_free() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    static MOST: AtomicUsize = AtomicUsize::new(0);
    let cores = std::thread::available_parallelism().unwrap().get();
    let slow = || {
        hashing::off_the_workers(|| {
            MOST.fetch_max(RUNNING.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(30));
            RUNNING.fetch_sub(1, Ordering::SeqCst);
        })
    };
    let tasks: Vec<_> = (0..cores * 4)
        .map(|at| {
            tokio::spawn(async move {
                if at % 2 == 0 {
                    slow().await.unwrap();
                } else {
                    let limit = std::time::Duration::from_millis(5);
                    let _given_up = tokio::time::timeout(limit, slow()).await;
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }
    let most = MOST.load(Ordering::SeqCst);
    assert!(
        (1..=cores).contains(&most),
        "{most} at once on {cores} cores"
    );
}

/// With one place to run and one to wait, a third caller is refused at once; the others finish.
#[tokio::test]
async fn a_full_queue_refuses() {
    let gate = std::sync::Arc::new(hashing::Gate::new(1, 1));
    let (free, busy) = std::sync::mpsc::channel::<()>();
    let runs = {
        let gate = gate.clone();
        tokio::spawn(async move { gate.run(move || busy.recv().is_ok()).await })
    };
    let waits = {
        let gate = gate.clone();
        tokio::spawn(async move { gate.run(|| 2).await })
    };
    while !(gate.is_full()) {
        tokio::task::yield_now().await;
    }
    let refused = gate.run(|| 3).await;
    assert!(matches!(
        refused,
        Err(crate::Error::PasswordQueueFull { waiting: 1 })
    ));
    free.send(()).unwrap();
    assert!(runs.await.unwrap().unwrap());
    assert_eq!(waits.await.unwrap().unwrap(), 2);
    assert_eq!(gate.run(|| 4).await.unwrap(), 4);
}

/// Memory that another password filled does not change a digest: the `argon2` crate's own hasher
/// agrees, whichever ran before.
#[test]
fn argon2id_agrees_with_the_crate_in_used_memory() {
    use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _};
    for plain in ["one", "two", "three"] {
        let ours = hashing::hash_plain(plain, Algorithm::Argon2id, 4).unwrap();
        let theirs = argon2::Argon2::default();
        theirs
            .verify_password(plain.as_bytes(), &PasswordHash::new(&ours).unwrap())
            .unwrap();
        let salt = argon2::password_hash::SaltString::from_b64("c29tZXNhbHRzb21l").unwrap();
        let small = argon2::Params::new(64, 3, 1, None).unwrap();
        let small = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, small)
            .hash_password(plain.as_bytes(), &salt)
            .unwrap()
            .to_string();
        assert!(hashing::verify(&small, plain));
        assert!(!hashing::verify(&small, "other"));
    }
}

/// The memory of a digest is there for the next one while passwords come in, and goes back to the
/// system when none has come for a while.
#[tokio::test]
async fn the_memory_of_a_digest_is_freed_when_no_password_comes() {
    use hashing::{Memory, KEPT_FOR};
    use std::sync::Mutex;
    use std::time::Duration;
    static SHARED: Mutex<Memory> = Mutex::new(Memory::new());
    let digest = || {
        let memory = Memory::take(&SHARED, 64);
        let at = memory.as_ptr() as usize;
        Memory::give_back(&SHARED, memory);
        at
    };
    tokio::task::yield_now().await;
    tokio::time::pause();
    let first = digest();
    for _ in 0..3 {
        tokio::time::sleep(KEPT_FOR - Duration::from_secs(1)).await;
        assert_eq!(digest(), first, "the next digest uses the same memory");
    }
    tokio::time::sleep(KEPT_FOR * 2 + Duration::from_secs(1)).await;
    assert_eq!(Memory::kept(&SHARED), 0);
    // And again after that.
    digest();
    assert_eq!(Memory::kept(&SHARED), 1);
    tokio::time::sleep(KEPT_FOR * 2 + Duration::from_secs(1)).await;
    assert_eq!(Memory::kept(&SHARED), 0);
}

/// The memory goes with the runtime that would have freed it, and outside a runtime none is kept.
#[test]
fn the_memory_of_a_digest_does_not_outlive_its_runtime() {
    use hashing::Memory;
    use std::sync::Mutex;
    static SHARED: Mutex<Memory> = Mutex::new(Memory::new());
    let digest = || Memory::give_back(&SHARED, Memory::take(&SHARED, 64));
    digest();
    assert_eq!(Memory::kept(&SHARED), 0);
    for _ in 0..2 {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async { digest() });
        assert_eq!(Memory::kept(&SHARED), 1);
        drop(runtime);
        assert_eq!(Memory::kept(&SHARED), 0);
    }
}

/// Threads that hashed a password hold none of its memory afterwards.
#[cfg(all(target_os = "linux", target_env = "gnu"))] // reads `/proc`; the memory is kept by glibc
#[test]
fn threads_that_hashed_keep_no_memory() {
    fn resident_kib() -> usize {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with("RssAnon")).unwrap();
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    }
    let digest = argon2id("right");
    let before = resident_kib();
    let hold = std::sync::Barrier::new(9);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..3 {
                    assert!(hashing::verify(&digest, "right"));
                }
                hold.wait();
                hold.wait();
            });
        }
        hold.wait();
        // Other tests of this process hash too: the least of a few readings counts.
        let held = (0..60)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(50));
                resident_kib().saturating_sub(before)
            })
            .find(|held| *held < 40 * 1024);
        hold.wait();
        // One digest's memory is 19 MiB.
        assert!(held.is_some(), "8 idle threads hold the memory of digests");
    });
}
