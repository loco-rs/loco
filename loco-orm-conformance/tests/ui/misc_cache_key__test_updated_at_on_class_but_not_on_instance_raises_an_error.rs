// cache_key_test.rb:123 `where(id: ..).select(:id).first.cache_version` raises `MissingAttributeError`: `updated_at` was not
// selected. A partly loaded record is a `Partial`, which has no cache version; the whole record has one.
use loco_orm::prelude::*;
use loco_orm::{CacheKey, Partial};

#[model(table_name = "cache_me_with_versions", cache_versioning)]
pub struct CacheMeWithVersion {
    pub id: Id<CacheMeWithVersion>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn version<M: CacheKey>(_record: &M) {}

fn whole(record: &CacheMeWithVersion) {
    version(record);
}

fn partial(record: &Partial<CacheMeWithVersion>) {
    version(record);
}

fn main() {}
