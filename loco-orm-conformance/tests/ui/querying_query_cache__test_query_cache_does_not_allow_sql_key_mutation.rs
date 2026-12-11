// query_cache_test.rb:505 a `sql.active_record` subscriber that mutates `payload[:sql]` (`downcase!`) raises `FrozenError`,
// so the cache key cannot be changed behind its back. `StatementEvent::sql` is a `&str`: mutating it is a type error.

use loco_orm::Db;

fn main() {
    let _ = |db: &Db| {
        db.on_statement(|e| {
            let mut sql = e.sql();
            sql.make_ascii_lowercase();
        })
    };
}
