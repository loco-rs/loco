//! What a new record holds before it is written: the token `has_secure_token on: :initialize` made, and the kind
//! of a single-table-inheritance model.

use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum]
pub enum Kind {
    #[stored("Firm")]
    Firm,
    #[stored("Client")]
    Client,
}

#[model(table_name = "nr_companies", sti(column = type_, default = Kind::Firm))]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<Kind>,
    #[column(secure_token(initialize))]
    pub token: Option<String>,
    #[column(secure_token)]
    pub api_key: Option<String>,
}

#[model(table_name = "nr_companies", sti(column = type_, kinds = [Kind::Client], within = [Company]))]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: Kind,
}

#[test]
fn a_new_record_reads_its_kind() {
    let company = |new| Company::query().build(new).read(Company::type_);
    assert_eq!(company(Company::new()), Some(Kind::Firm));
    let given = Company::new().set(Company::type_, Some(Kind::Client));
    assert_eq!(company(given), Some(Kind::Client));
    let none = Company::new().set(Company::type_, None);
    assert_eq!(company(none), None);
    let client = Client::query().build(Client::new());
    assert_eq!(client.read(Client::type_), Some(Kind::Client));
}

#[tokio::test]
async fn a_token_made_with_the_record_is_not_made_again_by_the_save() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let table =
        "CREATE TABLE nr_companies (id INTEGER PRIMARY KEY, type TEXT, token TEXT, api_key TEXT)";
    raw::execute(table).run().on(&db).await.unwrap();
    let new = Company::new();
    let token = new.attribute(Company::token);
    assert_eq!(token.as_ref().map(String::len), Some(24));
    assert_eq!(new.create().on(&db).await.unwrap().token, token);

    let blank = Company::new()
        .set(Company::token, "  ")
        .set(Company::api_key, "  ");
    let blank = blank.create().on(&db).await.unwrap();
    assert_eq!(blank.token.as_deref(), Some("  "));
    // One made by the save replaces a blank value.
    assert_eq!(blank.api_key.map(|key| key.len()), Some(24));
}
