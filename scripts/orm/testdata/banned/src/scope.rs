tokio::task_local! { static SCOPED: Arc<dyn DynExec>; }
static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(None);
static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(Some(x));
