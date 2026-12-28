//! `arel/visitors/dot_test.rb`: the Graphviz text of a node tree. Rails prints every node as
//! `<id> [label="<f0>Class|<f1>value"]` and every field as an edge `<id> -> <id> [label="field"]`;
//! the ids are Ruby object ids, so the checks look for the class label and the edge names, as the
//! Rails tests do. The Loco node that stands for each Arel class is named in the test.

use loco_orm_conformance::arel::{Named, User, UsersFoo, UsersTop};
use loco_orm_conformance::oracle::{check_match, check_passes, unchecked, Dialect as Rails};
use loco_orm_conformance::prelude::*;

/// Rails `assert_match "<string>", dot`: the string is escaped before it is a pattern.
fn label(class: &str) -> String {
    regex::escape(&format!("[label=\"<f0>{class}\"]"))
}

/// `assert_edge(name, dot)`.
fn edge(name: &str) -> String {
    format!("->.*label=\"{}\"", regex::escape(name))
}

fn has(dot: &str, class: &str) -> bool {
    dot.contains(&format!("<f0>{class}\""))
}

#[tokio::test]
async fn arel__visitors__dot__test_klass_name_gsub() {
    let _cx = Cx::arel().await;
    // Sum, Exists, Max, Min, Avg: the five functions, in the trace's order.
    let dots = [
        (avg(User::id.raw()).to_dot(), "Arel::Nodes::Avg"),
        (exists(User::query()).to_dot(), "Arel::Nodes::Exists"),
        (max(User::id.raw()).to_dot(), "Arel::Nodes::Max"),
        (min(User::id.raw()).to_dot(), "Arel::Nodes::Min"),
        (sum(User::id.raw()).to_dot(), "Arel::Nodes::Sum"),
    ];
    for (dot, class) in &dots {
        check_passes("L28", has(dot, class));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_named_function() {
    let _cx = Cx::arel().await;
    let dot = loco_orm::sql::function("omg", [loco_orm::sql::raw_expr::<i64>("*")]).to_dot();
    check_passes("L35", has(&dot, "Arel::Nodes::NamedFunction"));
}

#[tokio::test]
async fn arel__visitors__dot__test_klass_name_gsub_2() {
    let _cx = Cx::arel().await;
    // Not, Group, On, Grouping, Offset, Ordering, UnqualifiedColumn, ValuesList, Limit. `Ordering` is the class
    // `Ascending` and `Descending` come from.
    let by_name = User::query().group(User::name).select(User::name);
    let joined = User::query().join_as::<UsersFoo, _, _>(User::id.eq(UsersFoo::col(User::id)));
    let dots = [
        // `!` on one comparison takes the opposite operator, so the negated condition is one that has none.
        (
            (!(User::name.eq("a") | User::name.eq("b"))).to_dot(),
            "Arel::Nodes::Not",
        ),
        (by_name.to_dot(), "Arel::Nodes::Group"),
        (joined.to_dot(), "Arel::Nodes::On"),
        (
            (User::id, User::name)
                .in_list([(Id::new(1), "a".to_owned()), (Id::new(2), "b".to_owned())])
                .to_dot(),
            "Arel::Nodes::Grouping",
        ),
        (User::query().offset(1).to_dot(), "Arel::Nodes::Offset"),
        (
            User::query().order(User::id.desc()).to_dot(),
            "Arel::Nodes::Descending",
        ),
        (User::query().limit(1).to_dot(), "Arel::Nodes::Limit"),
    ];
    for (i, (dot, class)) in dots.iter().enumerate() {
        // Rails' seventh and eighth class.
        if i == 6 {
            let why = "the graph of an update or an insert has no columns and values to show";
            unchecked("L53", &["assert"], why);
            unchecked("L53", &["assert"], why);
        }
        check_passes("L53", has(dot, class));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_klass_name_gsub_3() {
    let _cx = Cx::arel().await;
    // Assignment, Between, DoesNotMatch, Equality, GreaterThan, GreaterThanOrEqual, In, LessThan,
    // LessThanOrEqual, Matches, NotEqual, NotIn, TableAlias, As, JoinSource, Casted.
    unchecked(
        "L79",
        &["assert"],
        "the graph of an update has no assignments to show",
    );
    let aliased = User::query().from_alias::<UsersFoo>();
    let dots = [
        (
            User::name.between("a", "b").to_dot(),
            "Arel::Nodes::Between",
        ),
        (
            User::name.not_like("a").to_dot(),
            "Arel::Nodes::DoesNotMatch",
        ),
        (User::name.eq("a").to_dot(), "Arel::Nodes::Equality"),
        (User::name.gt("a").to_dot(), "Arel::Nodes::GreaterThan"),
        (
            User::name.ge("a").to_dot(),
            "Arel::Nodes::GreaterThanOrEqual",
        ),
        (User::name.in_list(["a", "b"]).to_dot(), "Arel::Nodes::In"),
        (User::name.lt("a").to_dot(), "Arel::Nodes::LessThan"),
        (User::name.le("a").to_dot(), "Arel::Nodes::LessThanOrEqual"),
        (User::name.like("a").to_dot(), "Arel::Nodes::Matches"),
        (User::name.ne("a").to_dot(), "Arel::Nodes::NotEqual"),
        (
            User::name.not_in_list(["a", "b"]).to_dot(),
            "Arel::Nodes::NotIn",
        ),
        (aliased.to_dot(), "Arel::Nodes::TableAlias"),
        (User::id.raw().as_(Named::foo).to_dot(), "Arel::Nodes::As"),
        (User::query().to_dot(), "Arel::Nodes::JoinSource"),
    ];
    for (dot, class) in &dots {
        check_passes("L79", has(dot, class));
    }
    unchecked(
        "L79",
        &["assert"],
        "a value has its column's type already, so no node casts it: it is a `BindParam`",
    );
}

#[tokio::test]
async fn arel__visitors__dot__test_klass_name_gsub_4() {
    let _cx = Cx::arel().await;
    let and = (User::name.eq("a") & User::name.eq("b")).to_dot();
    check_passes("L91", has(&and, "Arel::Nodes::And"));
    let or = (User::name.eq("a") | User::name.eq("b")).to_dot();
    check_passes("L91", has(&or, "Arel::Nodes::Or"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_bindparam() {
    let _cx = Cx::arel().await;
    check_match(
        "L98",
        &val(1_i64).to_dot(),
        &label("Arel::Nodes::BindParam"),
    );
}

#[tokio::test]
async fn arel__visitors__dot__test_activemodel_attribute() {
    let _cx = Cx::arel().await;
    check_match(
        "L104",
        &User::query().limit(1).to_dot(),
        &label("ActiveModel::Attribute::WithCastValue"),
    );
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_currentrow() {
    let _cx = Cx::arel().await;
    let q = User::query()
        .select(count_of(User::id).over(Window::new().frame(Frame::rows_from(Bound::CurrentRow))));
    check_match("L110", &q.to_dot(), &label("Arel::Nodes::CurrentRow"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_distinct() {
    let _cx = Cx::arel().await;
    check_match(
        "L116",
        &User::query().distinct().to_dot(),
        &label("Arel::Nodes::Distinct"),
    );
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_case_and_friends() {
    let _cx = Cx::arel().await;
    let dot = case_of(User::name)
        .when("foo", 1_i64)
        .otherwise(0_i64)
        .to_dot();
    check_match("L127", &dot, &label("Arel::Nodes::Case"));
    check_match("L14#0", &dot, &edge("case"));
    check_match("L14#1", &dot, &edge("conditions"));
    check_match("L14#2", &dot, &edge("default"));
    check_match("L131", &dot, &label("Arel::Nodes::When"));
    check_match("L132", &dot, &label("Arel::Nodes::Else"));
    check_match("L133", &dot, &label("Arel::Nodes::Else"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_infixoperation() {
    let _cx = Cx::arel().await;
    let dot = val(1_i64).bit_and(val(2_i64)).to_dot();
    check_match("L141", &dot, &label("Arel::Nodes::InfixOperation"));
    check_match("L14#0", &dot, &edge("operator"));
    check_match("L14#1", &dot, &edge("left"));
    check_match("L14#2", &dot, &edge("right"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_regexp() {
    let _cx = Cx::arel().await;
    let dot = User::name.regexp("foo%").to_dot();
    check_match("L153", &dot, &label("Arel::Nodes::Regexp"));
    check_match("L14#0", &dot, &edge("left"));
    check_match("L14#1", &dot, &edge("right"));
    check_match("L14#2", &dot, &edge("case_sensitive"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_notregexp() {
    let _cx = Cx::arel().await;
    let dot = User::name.not_regexp("foo%").to_dot();
    check_match("L165", &dot, &label("Arel::Nodes::NotRegexp"));
    check_match("L14#0", &dot, &edge("left"));
    check_match("L14#1", &dot, &edge("right"));
    check_match("L14#2", &dot, &edge("case_sensitive"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_unaryoperation() {
    let _cx = Cx::arel().await;
    let dot = val(1_i64).bit_not().to_dot();
    check_match("L176", &dot, &label("Arel::Nodes::UnaryOperation"));
    check_match("L14#0", &dot, &edge("operator"));
    check_match("L14#1", &dot, &edge("expr"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_with() {
    let _cx = Cx::arel().await;
    let top = Query::<UsersTop>::cte(User::filter(User::karma.gt(100)).select(User::id));
    let dot = User::query()
        .with_cte(&top)
        .with_cte(&top)
        .with_cte(&top)
        .to_dot();
    check_match("L186", &dot, &label("Arel::Nodes::With"));
    check_match("L14#0", &dot, &edge("0"));
    check_match("L14#1", &dot, &edge("1"));
    check_match("L14#2", &dot, &edge("2"));
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_selectcore() {
    let _cx = Cx::arel().await;
    let dot = User::query().to_dot();
    check_match("L197", &dot, &label("Arel::Nodes::SelectCore"));
    for (i, name) in [
        "source",
        "projections",
        "wheres",
        "windows",
        "groups",
        "comment",
        "havings",
        "set_quantifier",
        "optimizer_hints",
    ]
    .iter()
    .enumerate()
    {
        check_match(&format!("L14#{i}"), &dot, &edge(name));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_selectstatement() {
    let _cx = Cx::arel().await;
    let dot = User::query().to_dot();
    check_match("L214", &dot, &label("Arel::Nodes::SelectStatement"));
    for (i, name) in ["cores", "limit", "orders", "offset", "lock", "with"]
        .iter()
        .enumerate()
    {
        check_match(&format!("L14#{i}"), &dot, &edge(name));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_insertstatement() {
    let _cx = Cx::arel().await;
    let dot = User::query().insert_dot();
    check_match("L228", &dot, &label("Arel::Nodes::InsertStatement"));
    for (i, name) in ["relation", "columns", "values", "select"]
        .iter()
        .enumerate()
    {
        check_match(&format!("L14#{i}"), &dot, &edge(name));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_updatestatement() {
    let _cx = Cx::arel().await;
    let dot = User::query().update_all_dot();
    check_match("L240", &dot, &label("Arel::Nodes::UpdateStatement"));
    for (i, name) in [
        "relation", "wheres", "values", "orders", "limit", "offset", "key",
    ]
    .iter()
    .enumerate()
    {
        check_match(&format!("L14#{i}"), &dot, &edge(name));
    }
}

#[tokio::test]
async fn arel__visitors__dot__test_arel_nodes_deletestatement() {
    let _cx = Cx::arel().await;
    let dot = User::query().delete_all_dot();
    check_match("L255", &dot, &label("Arel::Nodes::DeleteStatement"));
    for (i, name) in ["relation", "wheres", "orders", "limit", "offset", "key"]
        .iter()
        .enumerate()
    {
        check_match(&format!("L14#{i}"), &dot, &edge(name));
    }
}
