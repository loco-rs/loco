use loco_orm::prelude::*;

#[model(table_name = "logins")]
pub struct Login {
    pub id: Id<Login>,
    pub token: Option<String>,
}

#[model(table_name = "members")]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

fn rewrite_names_a_column_of_another_model() {
    // The closure is over a login's columns: a member's column is not one of them.
    let _ = AttrFilter::rewrite::<Login>(|column, text| {
        if column.is(Member::name) { String::new() } else { text }
    });
}

fn main() {}
