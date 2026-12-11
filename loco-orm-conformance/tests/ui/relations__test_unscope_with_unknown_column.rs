// relations_test.rb:2323 `test_unscope_with_unknown_column`: `unscope(where: :unknown_column)` names a
// column the table does not have, and Rails ignores it. A column is a constant of the model
// (`Comment::body`), so a name that is not one does not compile.

use loco_orm_conformance::ar::assoc::Comment;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Comment::query().unscope(Comment::unknown_column);
}
// probe-expects: E0599
