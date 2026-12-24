// Every future of an app that queries holds a database handle, and each `impl Future + Send`
// around it adds levels to the proof that it can move between threads. The default limit is
// 128: the handles may take 48 of it, the rest is left for the futures.
#![recursion_limit = "48"]

fn moves_between_threads<T: Send + Sync>() {}

fn main() {
    moves_between_threads::<loco_orm::Db>();
    moves_between_threads::<loco_orm::Transaction<'static>>();
    moves_between_threads::<loco_orm::Savepoint<'static>>();
    moves_between_threads::<loco_orm::Registry>();
}
