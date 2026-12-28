//! Operators the caller names, and the graph a query with a join, a group and an alias has.
use loco_orm::sql::{infix, prefix, raw_expr};

use super::*;

loco_orm::alias!(Neighbour = Shop as "neighbours");

/// The operator is written as given, with its operands' own values bound; what holds an operator is in parentheses.
#[tokio::test]
async fn an_operator_the_caller_names() {
    for db in shops("own_qo_named").await {
        let shifted = infix::<i64, _, _, _>(Item::id.raw(), "<<", 2_i32);
        let query = Item::query().order(Item::id.asc()).select(shifted);
        assert_eq!(
            query.all().on(&db).await.unwrap(),
            [Some(4), Some(8), Some(12)]
        );
        let flipped = Shop::query()
            .order(Shop::id.asc())
            .select(prefix::<i64, _>("-", Shop::rank + 1));
        assert_eq!(flipped.all().on(&db).await.unwrap(), [Some(-2), Some(1)]);
    }
}

/// `- -1`, not `--1`, which is a comment.
#[test]
fn two_operators_in_front_are_no_comment() {
    let twice = prefix::<i64, _>("-", prefix::<i64, _>("-", raw_expr::<i64>("1")));
    let text = loco_orm::sql::select(twice).to_sql(Dialect::Sqlite);
    assert_eq!(text.unwrap(), "SELECT - (- (1))");
}

/// `!` on a comparison with a value takes the opposite operator; on one with a raw SQL expression it is a `Not`.
#[test]
fn a_negated_comparison_takes_the_opposite_operator() {
    let opposite = !Shop::rank.eq(10);
    let dot = opposite.to_dot();
    assert!(dot.contains("Arel::Nodes::NotEqual\""), "{dot}");
    let sql = Shop::filter(opposite)
        .to_sql_inline(Dialect::Sqlite)
        .unwrap();
    assert!(sql.ends_with(r#"WHERE "shops"."rank" <> 10"#), "{sql}");

    let kept = !Shop::rank.eq(raw_expr::<i64>("10"));
    let dot = kept.to_dot();
    assert!(dot.contains("Arel::Nodes::Not\""), "{dot}");
}

/// Rails' `Arel::Visitors::Dot` names the condition of a join, each group and an aliased table.
#[test]
fn the_graph_shows_the_join_condition_the_groups_and_the_alias() {
    let joined = Shop::query()
        .from_alias::<Neighbour>()
        .group(Shop::name)
        .select(Shop::name)
        .to_dot();
    for class in ["TableAlias", "Group"] {
        assert!(
            joined.contains(&format!("Arel::Nodes::{class}\"")),
            "{joined}"
        );
    }
    let joined = Item::query().joins(Item::shop).to_dot();
    assert!(joined.contains("Arel::Nodes::On\""), "{joined}");
}
