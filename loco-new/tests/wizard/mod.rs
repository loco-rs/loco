mod matrix;
mod new;
mod no_terminal;

/// One target directory for every generated app: `loco-rs` and the other
/// dependencies compile once, and a run that is killed leaves no gigabytes of
/// artifacts beside each app.
fn shared_target() -> std::path::PathBuf {
    std::env::temp_dir().join("loco-new-wizard-target")
}

/// Held while an app builds into the shared target directory: two at once would
/// overwrite each other's artifacts. `#[serial]` alone does not always reach
/// the cases rstest generates. A panic in one test does not fail the next.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
