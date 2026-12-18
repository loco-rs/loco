tokio::task_local! { static SCOPED: Arc<dyn DynExec>; }
static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(None);
