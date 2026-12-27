static POOL: OnceLock<SqlitePool> = OnceLock::new();
thread_local! { static TX: RefCell<Option<Tx>> = RefCell::new(None); }
tokio::task_local! { static DB: Db; }
static CONN: Mutex<Option<Connection>> = Mutex::new(None);
// thread_local! in a comment is fine
static NAMES: &[&str] = &["a"];
