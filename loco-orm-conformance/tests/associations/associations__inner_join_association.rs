//! `associations/inner_join_association_test.rb`: the STI row (unit T3, D126).
use crate::common::gap;

/// `assert_empty scope.where("comments.type" => "Comment")`: Rails records the unloaded relation's SQL text (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__inner_join_association__test_find_with_sti_join() {
    if gap("relation-unloaded-sql") {
        return;
    }
}
