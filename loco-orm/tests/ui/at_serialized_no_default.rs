//! `serialize :content, type: Hash` reads NULL as the type's empty value, so the document type needs a
//! `Default`: a type without one is not a `Serialized` column.
use loco_orm::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoDefault {
    pub name: String,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<Serialized<NoDefault>>,
}

fn main() {}
