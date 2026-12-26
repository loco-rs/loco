// join_model_test.rb:344 `authors(:david).nothings` raises `HasManyThroughAssociationNotFoundError` with "Did you mean?": the `through` of the declaration is misspelled
// (`:kateggorizatons`), and the message suggests the declared relation.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(categorizations: Categorization)]
#[has_many(nothings: Category, through = kateggorizatons)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "categorizations")]
#[belongs_to(category: Category)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub author_id: Option<Id<Author>>,
    pub category_id: Option<Id<Category>>,
}

#[model(table_name = "categories")]
pub struct Category {
    pub id: Id<Category>,
}

fn main() {}
// probe-expects: E0425
