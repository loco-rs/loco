//! The behavior every real cache driver must have for counters, locks and
//! `get_or_refresh`. Each driver's test module instantiates the whole suite
//! with [`cache_contract!`], so `InMem`, `Database` (on `SQLite` and Postgres)
//! and `Redis` are held to the same cases.
//!
//! Time-dependent cases move time with [`pass`]: a driver that reads the app's
//! clock (`InMem`, `Database`) travels it, so no test waits; Redis keeps its
//! own time on the server, so there the test really sleeps. The two
//! `*_follows_the_clock` cases check the clock-driven drivers explicitly.
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use futures_util::future::join_all;

use crate::cache::{lock_key, Cache, CacheError, Refresh};
#[cfg(any(feature = "cache_inmem", feature = "with-db"))]
use crate::clock::Clock;

/// Instantiates the contract as `#[tokio::test]` functions. `$setup` is an
/// expression for a future that yields `(Cache, guard)`; the guard (a temp
/// directory, a container) lives for the length of the test.
macro_rules! cache_contract {
    ($setup:expr) => {
        #[tokio::test]
        async fn increment_from_missing_is_delta() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::increment_from_missing_is_delta(&cache).await;
        }

        #[tokio::test]
        async fn increment_is_atomic_under_50_concurrent_tasks() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::increment_is_atomic_under_50_concurrent_tasks(&cache)
                .await;
        }

        #[tokio::test]
        async fn increment_rejects_non_integer() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::increment_rejects_non_integer(&cache).await;
        }

        #[tokio::test]
        async fn increment_with_expiry_sets_ttl_only_on_create() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::increment_with_expiry_sets_ttl_only_on_create(&cache)
                .await;
        }

        #[tokio::test]
        async fn lock_is_exclusive() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::lock_is_exclusive(&cache).await;
        }

        #[tokio::test]
        async fn release_with_wrong_token_is_noop() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::release_with_wrong_token_is_noop(&cache).await;
        }

        #[tokio::test]
        async fn expired_lock_can_be_reacquired() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::expired_lock_can_be_reacquired(&cache).await;
        }

        #[tokio::test]
        async fn extend_after_takeover_returns_false() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::extend_after_takeover_returns_false(&cache).await;
        }

        #[tokio::test]
        async fn lock_and_value_with_same_name_do_not_collide() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::lock_and_value_with_same_name_do_not_collide(&cache)
                .await;
        }

        #[tokio::test]
        async fn get_or_refresh_serves_stale_while_one_refreshes() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::get_or_refresh_serves_stale_while_one_refreshes(
                &cache,
            )
            .await;
        }

        #[tokio::test]
        async fn get_or_refresh_miss_computes() {
            let (cache, _guard) = $setup.await;
            $crate::cache::drivers::contract::get_or_refresh_miss_computes(&cache).await;
        }
    };
}
pub(crate) use cache_contract;

const LONG: Duration = Duration::from_secs(60);

/// Lets `by` pass for `cache`: travels the driver's clock when it has one,
/// otherwise (Redis expires on the server) sleeps for real.
async fn pass(cache: &Cache, by: Duration) {
    match cache.driver.clock() {
        Some(clock) => clock.travel(chrono::Duration::from_std(by).expect("small duration")),
        None => tokio::time::sleep(by).await,
    }
}

fn is_not_an_integer<T>(result: Result<T, CacheError>) -> bool {
    matches!(result, Err(CacheError::NotAnInteger(_)))
}

pub(crate) async fn increment_from_missing_is_delta(cache: &Cache) {
    assert_eq!(cache.increment("count", 5).await.unwrap(), 5);
    assert_eq!(cache.increment("count", 1).await.unwrap(), 6);
    // A counter is a plain integer to `get`.
    assert_eq!(cache.get::<i64>("count").await.unwrap(), Some(6));
    assert_eq!(cache.decrement("count", 2).await.unwrap(), 4);
    assert_eq!(cache.decrement("stock", 3).await.unwrap(), -3);
    // And a plain integer that was inserted can be counted on.
    cache.insert("seeded", &40_i64).await.unwrap();
    assert_eq!(cache.increment("seeded", 2).await.unwrap(), 42);
}

pub(crate) async fn increment_is_atomic_under_50_concurrent_tasks(cache: &Cache) {
    let mut seen: Vec<i64> = join_all((0..50).map(|_| cache.increment("atomic", 1)))
        .await
        .into_iter()
        .map(|result| result.expect("increment"))
        .collect();
    seen.sort_unstable();
    // No update was lost, and no two callers were handed the same value.
    assert_eq!(seen, (1..=50).collect::<Vec<i64>>());
    assert_eq!(cache.get::<i64>("atomic").await.unwrap(), Some(50));
}

pub(crate) async fn increment_rejects_non_integer(cache: &Cache) {
    cache.insert("text", "hello").await.unwrap();
    assert!(is_not_an_integer(cache.increment("text", 1).await));
    assert!(is_not_an_integer(cache.decrement("text", 1).await));
    // The value is left as it was.
    assert_eq!(
        cache.get::<String>("text").await.unwrap().as_deref(),
        Some("hello")
    );

    cache.insert("float", &1.5_f64).await.unwrap();
    assert!(is_not_an_integer(cache.increment("float", 1).await));

    // Past the i64 range is refused too, and the counter keeps its value.
    cache.insert("max", &i64::MAX).await.unwrap();
    assert!(is_not_an_integer(cache.increment("max", 1).await));
    assert_eq!(cache.get::<i64>("max").await.unwrap(), Some(i64::MAX));
    assert!(is_not_an_integer(cache.decrement("any", i64::MIN).await));
}

pub(crate) async fn increment_with_expiry_sets_ttl_only_on_create(cache: &Cache) {
    let window = Duration::from_secs(2);
    assert_eq!(
        cache
            .increment_with_expiry("attempts", 1, window)
            .await
            .unwrap(),
        1
    );
    pass(cache, Duration::from_millis(1200)).await;
    // Still inside the window: counted, and the window does not move even
    // though this call asks for a much longer one.
    assert_eq!(
        cache
            .increment_with_expiry("attempts", 1, LONG)
            .await
            .unwrap(),
        2
    );
    pass(cache, Duration::from_millis(1200)).await;
    // The first call's window is over: the counter starts again.
    assert_eq!(cache.get::<i64>("attempts").await.unwrap(), None);
    assert_eq!(
        cache
            .increment_with_expiry("attempts", 1, window)
            .await
            .unwrap(),
        1
    );
    // A counter made without a TTL does not gain one later.
    assert_eq!(cache.increment("forever", 1).await.unwrap(), 1);
    assert_eq!(
        cache
            .increment_with_expiry("forever", 1, Duration::from_millis(200))
            .await
            .unwrap(),
        2
    );
    pass(cache, Duration::from_millis(600)).await;
    assert_eq!(cache.get::<i64>("forever").await.unwrap(), Some(2));
}

pub(crate) async fn lock_is_exclusive(cache: &Cache) {
    let mut won: Vec<_> = join_all((0..20).map(|_| cache.lock("job", LONG)))
        .await
        .into_iter()
        .filter_map(|result| result.expect("lock"))
        .collect();
    assert_eq!(won.len(), 1, "exactly one of 20 racing callers holds it");
    let lock = won.pop().expect("the winner");
    assert_eq!(lock.key(), "job");
    // Not reentrant: the holder asking again is refused like anyone else.
    assert!(cache.lock("job", LONG).await.unwrap().is_none());
    assert!(lock.release().await.unwrap());
    let again = cache.lock("job", LONG).await.unwrap().expect("free again");
    assert!(again.release().await.unwrap());

    // The closure form: runs when free, skips when held, releases on Err.
    let ran = cache
        .with_lock("job", LONG, || async { Ok::<_, CacheError>(7) })
        .await
        .unwrap();
    assert_eq!(ran, Some(7));
    let failed = cache
        .with_lock("job", LONG, || async {
            Err::<i32, _>(CacheError::Serialization("boom".to_string()))
        })
        .await;
    assert!(matches!(failed, Err(CacheError::Serialization(_))));
    let held = cache.lock("job", LONG).await.unwrap().expect("released");
    let skipped = cache
        .with_lock("job", LONG, || async { Ok::<_, CacheError>(8) })
        .await
        .unwrap();
    assert_eq!(skipped, None);
    assert!(held.release().await.unwrap());
}

pub(crate) async fn release_with_wrong_token_is_noop(cache: &Cache) {
    let lock = cache.lock("report", LONG).await.unwrap().expect("free");
    let stored = lock_key("report");
    assert!(!cache.driver.unlock(&stored, "not-the-token").await.unwrap());
    assert!(!cache
        .driver
        .extend_lock(&stored, "not-the-token", LONG)
        .await
        .unwrap());
    // Still held by the real owner.
    assert!(cache.lock("report", LONG).await.unwrap().is_none());
    assert!(lock.extend(LONG).await.unwrap());
    assert!(lock.release().await.unwrap());
    // Releasing a lock nobody holds is a no-op too.
    assert!(!cache.driver.unlock(&stored, "not-the-token").await.unwrap());
}

pub(crate) async fn expired_lock_can_be_reacquired(cache: &Cache) {
    let first = cache
        .lock("crashed", Duration::from_millis(300))
        .await
        .unwrap()
        .expect("free");
    assert!(cache.lock("crashed", LONG).await.unwrap().is_none());
    pass(cache, Duration::from_millis(700)).await;
    let second = cache
        .lock("crashed", LONG)
        .await
        .unwrap()
        .expect("the TTL freed it");
    // The late release of the first holder must not free the second's lock.
    assert!(!first.release().await.unwrap());
    assert!(cache.lock("crashed", LONG).await.unwrap().is_none());
    assert!(second.release().await.unwrap());
}

pub(crate) async fn extend_after_takeover_returns_false(cache: &Cache) {
    let first = cache
        .lock("slow", Duration::from_millis(300))
        .await
        .unwrap()
        .expect("free");
    assert_ne!(first.token(), "");
    pass(cache, Duration::from_millis(700)).await;
    // Expired and not yet taken over: there is nothing to extend.
    assert!(!first.extend(LONG).await.unwrap());
    let second = cache.lock("slow", LONG).await.unwrap().expect("expired");
    assert_ne!(first.token(), second.token());
    assert!(!first.extend(LONG).await.unwrap());
    assert!(!first.release().await.unwrap());
    // The new owner is untouched by either.
    assert!(second.extend(LONG).await.unwrap());
    assert!(second.release().await.unwrap());
}

pub(crate) async fn lock_and_value_with_same_name_do_not_collide(cache: &Cache) {
    cache.insert("feed", "cached").await.unwrap();
    let lock = cache.lock("feed", LONG).await.unwrap().expect("free");
    assert_eq!(
        cache.get::<String>("feed").await.unwrap().as_deref(),
        Some("cached")
    );
    cache.insert("feed", "again").await.unwrap();
    cache.remove("feed").await.unwrap();
    // Writing and removing the value did not release the lock.
    assert!(cache.lock("feed", LONG).await.unwrap().is_none());
    assert_eq!(cache.increment("feed", 1).await.unwrap(), 1);
    assert!(lock.release().await.unwrap());
    // And releasing the lock did not remove the value.
    assert_eq!(cache.get::<i64>("feed").await.unwrap(), Some(1));
}

pub(crate) async fn get_or_refresh_miss_computes(cache: &Cache) {
    let calls = AtomicUsize::new(0);
    let calls = &calls;
    let policy = Refresh::fresh(LONG);
    for _ in 0..2 {
        let value = cache
            .get_or_refresh("answer", policy, move || async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok::<i64, CacheError>(42)
            })
            .await
            .unwrap();
        assert_eq!(value, 42);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the second read is a hit");
    // The key holds an envelope, so a plain `get` cannot mistake it for T.
    assert!(matches!(
        cache.get::<i64>("answer").await,
        Err(CacheError::Deserialization(_))
    ));
    // An error from the closure is returned and nothing is stored.
    let failed = cache
        .get_or_refresh("broken", policy, || async {
            Err::<i64, _>(CacheError::Serialization("boom".to_string()))
        })
        .await;
    assert!(matches!(failed, Err(CacheError::Serialization(_))));
    assert!(!cache.contains_key("broken").await.unwrap());
}

pub(crate) async fn get_or_refresh_serves_stale_while_one_refreshes(cache: &Cache) {
    let policy = Refresh::fresh(Duration::from_secs(1)).stale(LONG);
    let seeded = cache
        .get_or_refresh("home", policy, || async { Ok::<i64, CacheError>(1) })
        .await
        .unwrap();
    assert_eq!(seeded, 1);
    pass(cache, Duration::from_millis(1300)).await;

    // Ten readers find it stale at once. The refresh is slow enough that the
    // other nine arrive while it runs.
    let calls = AtomicUsize::new(0);
    let calls = &calls;
    let values: Vec<i64> = join_all((0..10).map(|_| {
        cache.get_or_refresh("home", policy, move || async move {
            calls.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(200)).await;
            Ok::<i64, CacheError>(2)
        })
    }))
    .await
    .into_iter()
    .map(|result| result.expect("get_or_refresh"))
    .collect();
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one caller refreshed");
    assert!(values.contains(&2), "the refresher got the new value");
    assert!(
        values.contains(&1),
        "the others were served the stale value"
    );
    assert!(values.iter().all(|value| *value == 1 || *value == 2));

    // Fresh again, and the refresh lock was released.
    let after = cache
        .get_or_refresh("home", policy, || async { Ok::<i64, CacheError>(3) })
        .await
        .unwrap();
    assert_eq!(after, 2);
    let lock = cache
        .lock_in("home", crate::cache::refresh_lock_key("home"), LONG)
        .await
        .unwrap()
        .expect("released");
    assert!(lock.release().await.unwrap());
    // The refresh lock is not the app's lock of the same name.
    let app = cache.lock("home", LONG).await.unwrap().expect("free");
    assert!(app.release().await.unwrap());
}

/// For the drivers that expire by the app's clock: travelling past the TTL
/// frees a lock.
#[cfg(any(feature = "cache_inmem", feature = "with-db"))]
pub(crate) async fn lock_follows_the_clock(cache: &Cache, clock: &Clock) {
    clock.freeze();
    let first = cache
        .lock("nightly", Duration::from_secs(30))
        .await
        .unwrap()
        .expect("free");
    clock.travel(chrono::Duration::seconds(29));
    assert!(cache.lock("nightly", LONG).await.unwrap().is_none());
    assert!(first.extend(Duration::from_secs(30)).await.unwrap());
    clock.travel(chrono::Duration::seconds(29));
    assert!(
        cache.lock("nightly", LONG).await.unwrap().is_none(),
        "extended"
    );
    clock.travel(chrono::Duration::seconds(2));
    let second = cache
        .lock("nightly", LONG)
        .await
        .unwrap()
        .expect("ttl + 1s later it is free");
    assert!(!first.release().await.unwrap());
    assert!(second.release().await.unwrap());

    // A counter's window follows the same clock.
    let window = Duration::from_secs(600);
    assert_eq!(
        cache
            .increment_with_expiry("logins", 1, window)
            .await
            .unwrap(),
        1
    );
    clock.travel(chrono::Duration::seconds(599));
    assert_eq!(
        cache
            .increment_with_expiry("logins", 1, window)
            .await
            .unwrap(),
        2
    );
    clock.travel(chrono::Duration::seconds(2));
    assert_eq!(
        cache
            .increment_with_expiry("logins", 1, window)
            .await
            .unwrap(),
        1
    );
}

/// For the drivers that expire by the app's clock: travelling past `fresh`
/// makes `get_or_refresh` refresh, and past `fresh + stale` recompute.
#[cfg(any(feature = "cache_inmem", feature = "with-db"))]
pub(crate) async fn get_or_refresh_follows_the_clock(cache: &Cache, clock: &Clock) {
    clock.freeze();
    let policy = Refresh::fresh(Duration::from_secs(60)).stale(Duration::from_secs(600));
    let read = |value: i64| {
        cache.get_or_refresh("feed", policy, move || async move {
            Ok::<i64, CacheError>(value)
        })
    };
    assert_eq!(read(1).await.unwrap(), 1);
    clock.travel(chrono::Duration::seconds(59));
    assert_eq!(read(2).await.unwrap(), 1, "still fresh");
    clock.travel(chrono::Duration::seconds(2));
    assert_eq!(read(2).await.unwrap(), 2, "fresh + 1s: stale, refreshed");
    assert_eq!(read(3).await.unwrap(), 2, "fresh again");
    clock.travel(chrono::Duration::seconds(661));
    assert_eq!(read(4).await.unwrap(), 4, "past the stale window: gone");
}
