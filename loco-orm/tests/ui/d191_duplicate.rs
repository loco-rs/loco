use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = 1,
    Read = 1,
}

fn main() {}
