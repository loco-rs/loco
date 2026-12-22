tokio::task_local! { static SCOPED: TaskScope; }
static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(None);
