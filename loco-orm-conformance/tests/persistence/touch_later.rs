//! `touch_later_test.rb` (unit HY, D242): `belongs_to .. touch: true` through three levels.

use loco_orm_conformance::ar::assoc::hy::HyNode;
use loco_orm_conformance::fixtures::nodes;
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::n::Node;
use loco_orm_conformance::schema::t::Tree;

const FIXTURES: &[&str] = &["nodes", "trees"];

#[tokio::test]
async fn touch_later__test_touching_three_deep() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `previous_*_updated_at`: each row's stamp before the create, set a day back through the
    // unmanaged models so nothing restamps it.
    let then = tx.now().naive_utc() - chrono::Duration::days(1);
    Tree::filter(Tree::id.eq(Id::new(1)))
        .change()
        .set(Tree::updated_at, then)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    Node::filter(Node::id.in_list([
        Id::new(nodes::GRANDPARENT),
        Id::new(nodes::PARENT_A),
        Id::new(nodes::CHILD_ONE_OF_A),
    ]))
    .change()
    .set(Node::updated_at, then)
    .update_all()
    .on(&tx)
    .await
    .unwrap();
    // `Node.create! parent: nodes(:child_one_of_a), tree: trees(:root)`.
    HyNode::new()
        .set(HyNode::parent_id, Some(Id::new(nodes::CHILD_ONE_OF_A)))
        .set(HyNode::tree_id, Some(Id::new(1)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stamp = async |id: i64| Node::find(id).on(&tx).await.unwrap().updated_at.unwrap();
    check_instants(
        "L120",
        Instants::NotEqual,
        then,
        stamp(nodes::CHILD_ONE_OF_A).await,
    );
    check_instants(
        "L121",
        Instants::NotEqual,
        then,
        stamp(nodes::PARENT_A).await,
    );
    check_instants(
        "L122",
        Instants::NotEqual,
        then,
        stamp(nodes::GRANDPARENT).await,
    );
    let tree = Tree::find(1).on(&tx).await.unwrap().updated_at.unwrap();
    check_instants("L123", Instants::NotEqual, then, tree);
}
