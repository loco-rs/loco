use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = "zero",
    Read = 3,
}

fn main() {}
