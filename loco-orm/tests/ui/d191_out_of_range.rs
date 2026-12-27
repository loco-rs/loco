use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Read = 3_000_000_000,
}

fn main() {}
