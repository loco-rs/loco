use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Read(i32) = 3,
}

fn main() {}
