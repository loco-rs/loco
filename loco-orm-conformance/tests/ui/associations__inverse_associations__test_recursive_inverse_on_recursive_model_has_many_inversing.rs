// inverse_associations_test.rb:858 `test_recursive_inverse_on_recursive_model_has_many_inversing`: `belongs_to :branch, inverse_of: :branch` names the relation itself as
// its inverse; Rails raises `InverseOfAssociationRecursiveError` when `topic.branch.branch` is read. The `#[model]` macro sees both names
// where it is declared, and refuses to compile it (D2808).

use loco_orm::prelude::*;

#[model(table_name = "branches")]
#[belongs_to(branch: BrokenBranch, inverse_of = branch)]
pub struct BrokenBranch {
    pub id: Id<BrokenBranch>,
    pub branch_id: Option<Id<BrokenBranch>>,
}

fn main() {}
