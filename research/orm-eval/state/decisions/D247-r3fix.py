# HANDOFF (MS r3 fix, NOT applied): applies the review fix on top of a0cdb3f1: recursive projection_tuples!/order_tuples! (to 16 / 8), SPEC 4.6 restored to 16 with the Debug note, doc-comment rewrap, GAPS-PP superseded row, feature tests. Run it once from any cwd with python3, build, run loco-orm ms_features + ui, then one full verify.
import re
base='/home/user/loco/'
# 1. projection tuples: recursive, to 16
p=base+'loco-orm/src/query.rs'; s=open(p).read()
a=s.index("projection_tuple!((P1, I1));")
b=s.index("\nfn decode_row<S, I, P: Projection<S, I>>")
items=", ".join(f"(P{i}, I{i})" for i in range(1,17))
new='''/// `projection_tuple!` for every arity up to the list's length: each step implements the whole
/// list and recurses on its tail, so the impls are for 1, 2, .. n entries (the names only label
/// generic parameters). Up to 16 (SPEC §4.6).
macro_rules! projection_tuples {
    () => {};
    (($p:ident, $i:ident) $(, ($ps:ident, $is:ident))*) => {
        projection_tuples!($(($ps, $is)),*);
        projection_tuple!(($p, $i) $(, ($ps, $is))*);
    };
}

projection_tuples!(%s);
''' % items
s=s[:a]+new+s[b:]
open(p,'w').write(s)
# 2. order tuples: recursive, 2..8
p=base+'loco-orm/src/expr.rs'; s=open(p).read()
a=s.index("order_tuple!((O1, I1), (O2, I2));")
b=s.index("\n/// Comparison and ordering methods")
items=", ".join(f"(O{i}, I{i})" for i in range(1,9))
new='''/// `order_tuple!` for the arities 2 to the list's length (a single term is `Sort` or a bare
/// expression): each step implements the whole list and recurses on its tail. Up to 8 (SPEC §4.3).
macro_rules! order_tuples {
    (($o:ident, $i:ident)) => {};
    (($o:ident, $i:ident) $(, ($os:ident, $is:ident))+) => {
        order_tuples!($(($os, $is)),+);
        order_tuple!(($o, $i) $(, ($os, $is))+);
    };
}

order_tuples!(%s);
''' % items
s=s[:a]+new+s[b:]
open(p,'w').write(s)
# 3. SPEC
p=base+'loco-orm/SPEC.md'; s=open(p).read()
s=s.replace("A projection is one expression or a tuple of up to 12 (D247: 9 to 12 added; the 16 this line promised was never built); its output is the tuple of","A projection is one expression or a tuple of up to 16 (D247: 9 to 16 built; std's `Debug`, `PartialEq` and `Clone` stop at 12-tuples, so the rows of a 13 to 16 entry projection cannot be `assert_eq!`'d or `{:?}`'d as a whole); its output is the tuple of",1)
open(p,'w').write(s)
# 4. doc comment rewrap
p=base+'loco-orm-conformance/tests/arel/arel__select_manager_bx.rs'; s=open(p).read()
a=s.index("//! `arel/select_manager_test.rb`"); b=s.index("use loco_orm::model;")
s=s[:a]+'''//! `arel/select_manager_test.rb`, units BX (D236) and MS (D247): the rows that read from a
//! subselect under an alias, compared through the `derived-alias-names` reason.
//! `can make a subselect` is `Query::<Foo>::derived(Zomg::query().select(..))`;
//! `from should support any ast` is `Query::<Omg>::derived(User::query().select(<every column>))`.
//! The join row stays gapped (`join-subquery-alias`, see GAPS-PP).

'''+s[b:]
open(p,'w').write(s)
# 5. GAPS-PP superseded note
p=base+'research/orm-eval/state/GAPS-PP.md'; s=open(p).read().rstrip("\n")+"\n"
s+="| arel | MS r3 (D247): the r2 row above that says `from should support any ast` and `from-alias-literal` stay gapped is SUPERSEDED by the `from-alias-literal closed (MS r3, D247)` row; only `join-subquery-alias` (the join row) stays | n/a | n/a | §4.11 |\n"
open(p,'w').write(s)
# 6. feature tests
p=base+'loco-orm/tests/ms_features.rs'; s=open(p).read()
s=s.replace('''#[test]
fn derived_reads_a_select''','''#[test]
fn eight_order_terms_and_sixteen_projection_entries_compile() {
    snap(
        "order 8",
        |d| {
            Post::query()
                .order_by((
                    Post::id.asc(),
                    Post::title.asc(),
                    Post::tags_count.asc(),
                    Post::note.asc(),
                    Post::id.desc(),
                    Post::title.desc(),
                    Post::tags_count.desc(),
                    Post::note.desc(),
                ))
                .select(Post::id)
                .to_sql(d)
        },
        r#"SELECT "ms_posts"."id" FROM "ms_posts" ORDER BY "ms_posts"."id" ASC, "ms_posts"."title" ASC, "ms_posts"."tags_count" ASC, "ms_posts"."note" ASC, "ms_posts"."id" DESC, "ms_posts"."title" DESC, "ms_posts"."tags_count" DESC, "ms_posts"."note" DESC"#,
        r#"SELECT "ms_posts"."id" FROM "ms_posts" ORDER BY "ms_posts"."id" ASC, "ms_posts"."title" ASC, "ms_posts"."tags_count" ASC, "ms_posts"."note" ASC, "ms_posts"."id" DESC, "ms_posts"."title" DESC, "ms_posts"."tags_count" DESC, "ms_posts"."note" DESC"#,
    );
}

#[test]
fn derived_reads_a_select''',1)
s=s.replace('''    // A loaded relation answers''','''    // A projection of 16 entries (SPEC §4.6) reads and decodes every one.
    let wide = Post::query()
        .order_by(Post::id.asc())
        .select((
            Post::id, Post::id, Post::id, Post::id, Post::id, Post::id, Post::id, Post::id,
            Post::id, Post::id, Post::id, Post::id, Post::id, Post::id, Post::id, Post::tags_count,
        ))
        .all(db)
        .await?;
    assert_eq!(wide.len(), 3);
    assert!(wide[0].0 == wide[0].14);
    assert_eq!(wide[1].15, 2);
    // A loaded relation answers''',1)
open(p,'w').write(s)
