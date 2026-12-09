// eager_test.rb:1660 `test_preloading_a_regular_association_with_a_typo_through_a_polymorphic_
// association_still_raises`: Rails raises `ActiveRecord::AssociationNotFoundError` for
// `preload(sponsorable: :typo)`. The nested include under a polymorphic variant is a typed
// relation, so a name that is not a relation of the variant's model does not compile (D546).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::ag::{AgNestedAuthor, AgNestedSponsor};

fn main() {
    let _ = AgNestedSponsor::query()
        .with(AgNestedSponsor::sponsorable.on_ag_nested_author(AgNestedAuthor::typo));
}
