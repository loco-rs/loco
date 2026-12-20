//! `database_configurations/hash_config_test.rb` pool rows (unit QR, D1050): each test is named
//! after its manifest id and asks `PoolSettings` the question the Rails test asked. `nil` is
//! `None`; a key left out is not in the pairs.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use std::time::Duration;

use loco_orm::pool_settings::PoolSettings;
use loco_orm::Error;

type Pairs<'a> = &'a [(&'a str, Option<&'a str>)];

fn s(pairs: Pairs<'_>) -> PoolSettings {
    PoolSettings::from_pairs(pairs).unwrap()
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
const fn secs(n: u64) -> Option<Duration> {
    Some(Duration::from_secs(n))
}

const P: &str = "database_configurations__hash_config__";

macro_rules! row {
    ($name:ident, $body:expr) => {
        #[test]
        fn $name() {
            let _ = P;
            #[allow(clippy::redundant_closure_call)]
            ($body)();
        }
    };
}

row!(
    database_configurations__hash_config__test_allows_pool_and_max_connections_when_same_value,
    || {
        assert_eq!(
            s(&[("pool", Some("6")), ("max_connections", Some("6"))]).max_connections,
            Some(6)
        );
    }
);
row!(
    database_configurations__hash_config__test_max_age_default_when_nil,
    || {
        assert_eq!(s(&[("max_age", None)]).max_age, None);
    }
);
row!(
    database_configurations__hash_config__test_max_age_overrides_with_value,
    || {
        assert_eq!(s(&[("max_age", Some("500"))]).max_age, secs(500));
    }
);
row!(
    database_configurations__hash_config__test_when_no_max_age_uses_default,
    || {
        assert_eq!(s(&[]).max_age, None);
    }
);
row!(
    database_configurations__hash_config__test_keepalive_default_when_nil,
    || {
        assert_eq!(s(&[("keepalive", None)]).keepalive, secs(600));
    }
);
row!(
    database_configurations__hash_config__test_keepalive_overrides_with_value,
    || {
        assert_eq!(s(&[("keepalive", Some("500"))]).keepalive, secs(500));
    }
);
row!(
    database_configurations__hash_config__test_when_no_keepalive_uses_default,
    || {
        assert_eq!(s(&[]).keepalive, secs(600));
    }
);
row!(
    database_configurations__hash_config__test_keepalive_false_disables_it,
    || {
        assert_eq!(s(&[("keepalive", Some("false"))]).keepalive, None);
    }
);
row!(
    database_configurations__hash_config__test_keepalive_zero_disables_it,
    || {
        assert_eq!(s(&[("keepalive", Some("0"))]).keepalive, None);
    }
);
row!(
    database_configurations__hash_config__test_max_connections_unlimited_when_nil,
    || {
        assert_eq!(s(&[("max_connections", None)]).max_connections, None);
    }
);
row!(
    database_configurations__hash_config__test_max_connections_unlimited_when_negative_one,
    || {
        assert_eq!(s(&[("max_connections", Some("-1"))]).max_connections, None);
    }
);
row!(
    database_configurations__hash_config__test_max_connections_zero_means_zero,
    || {
        assert_eq!(
            s(&[("max_connections", Some("0"))]).max_connections,
            Some(0)
        );
    }
);
row!(
    database_configurations__hash_config__test_max_connections_overrides_with_value,
    || {
        assert_eq!(
            s(&[("max_connections", Some("10"))]).max_connections,
            Some(10)
        );
    }
);
row!(
    database_configurations__hash_config__test_when_no_max_connections_uses_default,
    || {
        assert_eq!(s(&[]).max_connections, Some(5));
    }
);
row!(
    database_configurations__hash_config__test_max_threads_fallback_when_unlimited_connections,
    || {
        assert_eq!(s(&[("max_connections", None)]).max_threads(), 5);
    }
);
row!(
    database_configurations__hash_config__test_max_threads_fallback_when_negative_connections,
    || {
        assert_eq!(s(&[("max_connections", Some("-1"))]).max_threads(), 5);
    }
);
row!(
    database_configurations__hash_config__test_min_connections_default_when_nil,
    || {
        assert_eq!(s(&[("min_connections", None)]).min_connections, 0);
    }
);
row!(
    database_configurations__hash_config__test_min_connections_overrides_with_value,
    || {
        assert_eq!(s(&[("min_connections", Some("5"))]).min_connections, 5);
    }
);
row!(
    database_configurations__hash_config__test_when_no_min_connections_uses_default,
    || {
        assert_eq!(s(&[]).min_connections, 0);
    }
);
row!(
    database_configurations__hash_config__test_min_threads_with_value,
    || {
        assert_eq!(s(&[("min_threads", Some("1"))]).min_threads, 1);
    }
);
row!(
    database_configurations__hash_config__test_min_threads_default,
    || {
        assert_eq!(s(&[]).min_threads, 0);
    }
);
row!(
    database_configurations__hash_config__test_max_threads_with_value,
    || {
        assert_eq!(s(&[("max_threads", Some("10"))]).max_threads(), 10);
    }
);
row!(
    database_configurations__hash_config__test_max_threads_default_uses_max_connections_default,
    || {
        let c = s(&[]);
        assert_eq!((c.max_connections, c.max_threads()), (Some(5), 5));
    }
);
row!(
    database_configurations__hash_config__test_max_threads_uses_max_connections_when_set,
    || {
        let c = s(&[("max_connections", Some("1"))]);
        assert_eq!((c.max_connections, c.max_threads()), (Some(1), 1));
    }
);
row!(
    database_configurations__hash_config__test_max_queue_is_max_threads_multiplied_by_4,
    || {
        let c = s(&[]);
        assert_eq!((c.max_threads(), c.max_queue()), (5, c.max_threads() * 4));
    }
);
row!(
    database_configurations__hash_config__test_checkout_timeout_default_when_nil,
    || {
        assert_eq!(
            s(&[("checkout_timeout", None)]).checkout_timeout,
            Duration::from_secs(5)
        );
    }
);
row!(
    database_configurations__hash_config__test_checkout_timeout_overrides_with_value,
    || {
        assert_eq!(
            s(&[("checkout_timeout", Some("0"))]).checkout_timeout,
            Duration::ZERO
        );
    }
);
row!(
    database_configurations__hash_config__test_when_no_checkout_timeout_uses_default,
    || {
        assert_eq!(s(&[]).checkout_timeout, Duration::from_secs(5));
    }
);
row!(
    database_configurations__hash_config__test_reaping_frequency_default_when_nil,
    || {
        assert_eq!(s(&[("reaping_frequency", None)]).reaping_frequency, None);
    }
);
row!(
    database_configurations__hash_config__test_reaping_frequency_overrides_with_value,
    || {
        assert_eq!(
            s(&[("reaping_frequency", Some("0"))]).reaping_frequency,
            Some(Duration::ZERO)
        );
    }
);
row!(
    database_configurations__hash_config__test_when_no_reaping_frequency_uses_default,
    || {
        assert_eq!(s(&[]).reaping_frequency, secs(20));
    }
);
row!(
    database_configurations__hash_config__test_reaping_frequency_is_reduced_for_low_keepalive,
    || {
        assert_eq!(s(&[("keepalive", Some("15"))]).reaping_frequency, secs(15));
    }
);
row!(
    database_configurations__hash_config__test_idle_timeout_default_when_nil,
    || {
        assert_eq!(s(&[("idle_timeout", None)]).idle_timeout, None);
    }
);
row!(
    database_configurations__hash_config__test_idle_timeout_overrides_with_value,
    || {
        assert_eq!(s(&[("idle_timeout", Some("1"))]).idle_timeout, secs(1));
    }
);
row!(
    database_configurations__hash_config__test_when_no_idle_timeout_uses_default,
    || {
        assert_eq!(s(&[]).idle_timeout, secs(300));
    }
);
row!(
    database_configurations__hash_config__test_idle_timeout_nil_when_less_than_or_equal_to_zero,
    || {
        assert_eq!(s(&[("idle_timeout", Some("0"))]).idle_timeout, None);
    }
);

#[test]
fn ambiguous_pool_keys_stay_errors() {
    assert!(matches!(
        PoolSettings::from_pairs(&[("pool", Some("6")), ("max_connections", Some("10"))]),
        Err(Error::Configuration(m)) if m.contains("Ambiguous")
    ));
}
