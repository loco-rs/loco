// Rails' `KeyError: key not found: :bad`: a token purpose is a type declared for its model, so a
// purpose another model declared is refused where it is written.
use loco_orm::prelude::*;
use loco_orm::token_for;

#[model(table_name = "sg_users")]
pub struct User {
    pub id: Id<User>,
}

#[model(table_name = "sg_slugs")]
pub struct Slug {
    pub id: Id<Slug>,
}

token_for!(pub Lookup for User = "lookup");

async fn find(db: &Db, token: &str) -> Result<()> {
    Slug::find_by_token_for::<Lookup, _>(token, db).await?;
    Ok(())
}

fn main() {}
