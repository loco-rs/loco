use loco_orm::AttrFilter;

fn filter_by_a_string() {
    // A column is named by its typed constant (`User::password`), never by a string.
    let _ = AttrFilter::column("password");
}

fn main() {}
