// has_many_associations_test.rb `test_modifying_a_through_a_has_many_should_raise`: `authors(:mary).comments`
// is `has_many :comments, through: :posts`, whose source (`Post#comments`) is a `has_many`; every writer
// raises `HasManyThroughCantAssociateThroughHasOneOrManyReflection`. The writers need a `belongs_to`
// source (`ThroughSource`), so none of them compiles (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::f1::{Author, Comment};

async fn probe(db: &Db, mary: &Author, greetings: &Comment, more_greetings: &Comment) {
    let _ = mary.assoc(Author::comments).replace(&[greetings.clone(), more_greetings.clone()], db).await;
    let _ = mary.assoc(Author::comments).set_ids([greetings.id, more_greetings.id], db).await;
    let _ = mary.assoc(Author::comments).push(greetings, db).await;
    let _ = mary.assoc(Author::comments).delete(greetings, db).await;
}

fn main() {}
