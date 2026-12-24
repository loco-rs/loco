use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
pub struct Tenant {
    pub id: Id<Tenant>,
    pub name: String,
}

#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(tenant: Tenant)]
pub struct Document {
    pub id: Id<Document>,
    pub title: String,
}

impl TenantModel for Document {
    type TenantId = Id<Tenant>;
    const TENANT_COLUMN: &'static str = "tenant_id";
}

pub struct DocumentParams {
    pub title: String,
}
