//! `logger.pretty_backtrace` gives backtraces without changing the
//! environment, which other threads may be reading.
//!
//! The setting is process-wide, so the test runs itself again.

use std::process::Command;

use super::*;

const INSIDE: &str = "LOCO_TEST_PRETTY_BACKTRACE";

#[tokio::test]
async fn pretty_backtrace_leaves_the_environment_alone() {
    if std::env::var_os(INSIDE).is_some() {
        return inside().await;
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "pretty_backtrace::pretty_backtrace_leaves_the_environment_alone",
            "--exact",
            "--nocapture",
        ])
        .env(INSIDE, "1")
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert_eq!(text.matches("a panic on purpose").count(), 1, "{text}");
    assert_eq!(text.matches("stack backtrace:").count(), 1, "{text}");
}

async fn inside() {
    assert!(!matches!(
        Error::string("before").bt(),
        Error::WithBacktrace { .. }
    ));
    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.logger.pretty_backtrace = true;
        let boot = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, config)
            .await
            .unwrap();
        boot.app_context.db.close().await;
        test_db.drop_db().await;
    })
    .await;
    assert_eq!(std::env::var_os("RUST_BACKTRACE"), None);
    assert!(matches!(
        Error::string("after").bt(),
        Error::WithBacktrace { .. }
    ));
    let panicked = std::thread::spawn(|| panic!("a panic on purpose")).join();
    assert!(panicked.is_err());
}
