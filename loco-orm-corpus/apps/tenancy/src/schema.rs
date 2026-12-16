//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

pub struct CreateTenancy;

impl Change for CreateTenancy {
    fn change(&self, s: &mut Schema) {
        s.create_table("members", |t| {
            t.id();
            t.big_integer("tenant_id").null();
            t.string("email").limit(30);
            t.string("name").limit(30);
            t.index("tenant_id");
        });
        for table in ["acme_widgets", "beta_widgets"] {
            s.create_table(table, |t| {
                t.id();
                t.string("name").limit(30);
            });
        }
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_tenancy", CreateTenancy),
    )
    .up()
    .await
    .expect("migrate");
    // One table name in two schemas (PostgreSQL only).
    if db.dialect() == Dialect::Postgres {
        for schema in ["t_acme", "t_beta"] {
            for sql in [
                format!("CREATE SCHEMA IF NOT EXISTS {schema}"),
                format!("CREATE TABLE IF NOT EXISTS {schema}.docs (id bigserial PRIMARY KEY, title varchar(30) NOT NULL)"),
            ] {
                raw::execute(&sql).run(db).await.expect("schema");
            }
        }
    }
}

tokio::task_local! {
    /// Rails' `Current.tenant_id`: one value per task, set and restored by blocks.
    pub static CURRENT: std::cell::Cell<Option<i64>>;
}

pub fn tenant() -> Option<i64> {
    CURRENT.try_with(std::cell::Cell::get).ok().flatten()
}

pub fn set_tenant(id: Option<i64>) {
    let _ = CURRENT.try_with(|c| c.set(id));
}

/// `Current.set(tenant_id: id) { .. }`: the previous tenant comes back when the block ends or fails.
pub async fn with_tenant<T>(id: i64, f: impl std::future::Future<Output = T>) -> T {
    let before = tenant();
    set_tenant(Some(id));
    let out = std::panic::AssertUnwindSafe(f);
    let out = futures::FutureExt::catch_unwind(out).await;
    set_tenant(before);
    match out {
        Ok(v) => v,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// `default_scope { where(tenant_id: Current.tenant_id) }`
fn current_tenant(q: Query<Member>) -> Query<Member> {
    match tenant() {
        Some(id) => q.filter(Member::tenant_id.eq(id)),
        None => q.filter(Member::tenant_id.is_null()),
    }
}

#[model(default_scope = current_tenant)]
pub struct Member {
    pub id: Id<Member>,
    pub tenant_id: Option<i64>,
    #[validate(uniqueness(scope = tenant_id))]
    pub email: String,
    pub name: String,
}

pub mod acme {
    use loco_orm::prelude::*;
    /// `Widget.table_name_prefix = "acme_"`: a prefix is part of the model, one model per tenant.
    #[model(table_prefix = "acme_")]
    pub struct Widget {
        pub id: Id<Widget>,
        pub name: String,
    }
}

pub mod beta {
    use loco_orm::prelude::*;
    #[model(table_prefix = "beta_")]
    pub struct Widget {
        pub id: Id<Widget>,
        pub name: String,
    }
}

#[model(table_name = "docs")]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
}
