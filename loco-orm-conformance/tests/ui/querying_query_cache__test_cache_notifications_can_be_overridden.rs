// query_cache_test.rb:472 `def connection.cache_notification_info(sql, name, binds) = super.merge(neat: true)`: a singleton method overrides what a cache hit tells the subscribers.
// A connection is a value of a fixed type with no per-object methods to redefine: there is no `cache_notification_info` on a cached executor to override.

use loco_orm::Cached;

fn probe<E: loco_orm::Executor>(cache: &Cached<'_, E>) {
    let _ = cache.cache_notification_info("select 1");
}

fn main() {}
// probe-expects: E0599
