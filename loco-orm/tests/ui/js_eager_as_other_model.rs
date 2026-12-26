include!("support/models.rs");

alias!(pub Earlier = User as "earlier");

#[allow(dead_code)]
async fn wrong_target(db: &Db) {
    // `User::posts` reaches posts; an alias of `User` does not fit, the alias must name
    // the relation's target.
    let _ = User::query().eager_load_as::<Earlier, _, _>(User::posts).all().on(db).await;
}

fn main() {}
