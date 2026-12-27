use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
pub struct Patient {
    pub id: Id<Patient>,
    #[encrypts]
    pub notes: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}
