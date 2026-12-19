// cache_key_test.rb:126 `where(id: record.id).select(:id).first.cache_version` raises
// `ActiveModel::MissingAttributeError` (`updated_at` was not selected). A partial select returns
// the selected columns, not a record: it has no `cache_version`, so the call does not compile.

use loco_orm::prelude::*;
use loco_orm::CacheKey;

#[model(table_name = "cache_me_with_versions", cache_versioning)]
pub struct CacheMeWithVersion {
    pub id: Id<CacheMeWithVersion>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn needs_a_record<M: CacheKey>(_row: &M) {}

async fn version(db: &Db) -> Result<()> {
    let row = CacheMeWithVersion::query()
        .select(CacheMeWithVersion::id)
        .first().on(db)
        .await?;
    needs_a_record(&row);
    Ok(())
}

fn main() {}
