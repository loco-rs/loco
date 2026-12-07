#!/usr/bin/env python3
"""Generate the KPI 8 hand-written defect patches (D227).

Each class is one exact-text replacement in loco-orm/src. The patch is a git-format diff that
`git apply` accepts against the base commit; the base is read from the working tree, so run
this on the commit the patches should apply to. The old text must occur exactly once.
"""
import difflib, pathlib, subprocess, sys

ROOT = pathlib.Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())
OUT = ROOT / "research/orm-eval/state/kpi8/patches"
S = "loco-orm/src/"

# (class, file, old, new, statement)
C = [
("page-offset-off-by-one", "query.rs",
 "self.ast.offset = Some((page - 1).saturating_mul(page_size));",
 "self.ast.offset = Some(page.saturating_mul(page_size));",
 "paginate skips one page too many: OFFSET is page*size instead of (page-1)*size"),
("ident-quote-not-doubled", "render/sql.rs",
 "            if i > 0 {\n                self.push(\"\\\"\\\"\");",
 "            if i > 0 {\n                self.push(\"\\\"\");",
 "an embedded double quote in an identifier is written once instead of doubled"),
("null-compared-with-equals", "render/expr.rs",
 "            let op = if matches!(node, Node::IsNull(_)) {\n                Op::Is\n            } else {\n                Op::IsNot\n            };",
 "            let op = if matches!(node, Node::IsNull(_)) {\n                Op::Eq\n            } else {\n                Op::Ne\n            };",
 "IS NULL / IS NOT NULL rendered as = NULL / <> NULL"),
("distinct-drops-order-by", "render/select.rs",
 "    if !ast.order.is_empty() {\n        out.push(\" ORDER BY \");",
 "    if !ast.order.is_empty() && !ast.distinct {\n        out.push(\" ORDER BY \");",
 "ORDER BY is lost on a DISTINCT select"),
("in-empty-list-inverted", "render/expr.rs",
 "out.push(if *negated { \"(1 = 1)\" } else { \"(1 = 0)\" });",
 "out.push(if *negated { \"(1 = 0)\" } else { \"(1 = 1)\" });",
 "IN () matches everything and NOT IN () matches nothing"),
("between-bounds-swapped", "render/expr.rs",
 "            atom::<D, S>(low, out)?;\n            out.push(\" AND \");\n            atom::<D, S>(high, out)",
 "            atom::<D, S>(high, out)?;\n            out.push(\" AND \");\n            atom::<D, S>(low, out)",
 "BETWEEN writes its bounds high AND low, so the range is empty"),
("sqlite-offset-without-limit", "render/select.rs",
 "if ast.limit.is_none() && D::DIALECT == Dialect::Sqlite {",
 "if false && ast.limit.is_none() && D::DIALECT == Dialect::Sqlite {",
 "SQLite OFFSET without LIMIT is rendered without the LIMIT -1 SQLite needs"),
("group-by-first-key-only", "render/select.rs",
 "        list_w(out, &ast.group_by, |o, g| expr::<D, S>(g, o))?;",
 "        list_w(out, &ast.group_by[..1], |o, g| expr::<D, S>(g, o))?;",
 "GROUP BY with several keys renders only the first"),
("left-join-aliased-as-inner", "render/select.rs",
 "        out.push(if join.left {\n            \" LEFT JOIN \"",
 "        out.push(if join.left && join.alias.is_none() {\n            \" LEFT JOIN \"",
 "an aliased LEFT JOIN is rendered as INNER JOIN"),
("lock-nowait-dropped", "render/compound.rs",
 "        LockWait::Nowait => out.push(\" NOWAIT\"),",
 "        LockWait::Nowait => {}",
 "FOR UPDATE NOWAIT loses its NOWAIT and blocks (PostgreSQL)"),
("lock-share-as-update", "render/compound.rs",
 "        LockStrength::Share => \" FOR SHARE\",",
 "        LockStrength::Share => \" FOR UPDATE\",",
 "a shared lock is taken as an exclusive one (PostgreSQL)"),
("upsert-conflict-target-ignored", "render/dml.rs",
 "    if !conflict.target.is_empty() {",
 "    if false && !conflict.target.is_empty() {",
 "ON CONFLICT (cols) is written without its target"),
("count-ignores-limit", "query.rs",
 "    let windowed = ast.limit.is_some() || ast.offset.is_some();\n    if !ast.set_ops",
 "    let windowed = false;\n    if !ast.set_ops",
 "count of a limited/offset query counts the whole table"),
("count-distinct-counts-duplicates", "query.rs",
 "    } else if windowed || ast.distinct || !ast.group_by.is_empty()",
 "    } else if windowed || !ast.group_by.is_empty()",
 "count of a DISTINCT query counts duplicate rows"),
("paginate-total-is-window", "query.rs",
 "        whole.limit = None;\n        whole.offset = None;\n        let total_items",
 "        let total_items",
 "paginate's total_items counts only the current page"),
("last-window-offset-lost", "query.rs",
 "    ast.offset = (skip > 0).then_some(skip);\n    ast",
 "    ast.offset = None;\n    ast",
 "reading a window backwards forgets the rows to skip"),
("ids-eager-duplicates", "query.rs",
 "                    if !(dedupe && out.contains(&key)) {",
 "                    if true {",
 "ids of a query that eager-loads a has_many repeats each key"),
("autosave-fk-not-written", "write/graph.rs",
 "        let inject = link_values::<R>(&one_hop::<R>(), &key);\n        match child",
 "        let _ = &key;\n        let inject = Vec::new();\n        match child",
 "a saved has_many/has_one child is stored without its foreign key"),
("belongs-to-key-not-copied", "write/graph.rs",
 "                values.push((hop.from_col, saved.key().to_bind()));\n                Ok(())",
 "                let _ = (&saved, hop.from_col);\n                Ok(())",
 "a belongs_to parent is saved but its key never reaches the child's foreign key"),
("dirty-tracking-text-unchanged", "write.rs",
 "        (Bind::Null(_), Bind::Null(_)) => true,\n        _ => a == b,",
 "        (Bind::Null(_), Bind::Null(_)) => true,\n        (Bind::Text(_), Bind::Text(_)) => true,\n        _ => a == b,",
 "a changed text field is not seen as a change, so the UPDATE omits it"),
("counter-cache-not-decremented", "write.rs",
 "    let op = if delta < 0 { BinOp::Sub } else { BinOp::Add };",
 "    let op = BinOp::Add;",
 "counter_cache goes up when a child is destroyed instead of down"),
("touch-parent-new-only-skipped", "write.rs",
 "    let moved = old.filter(|old| new.as_ref() != Some(old));\n    for key in new.into_iter().chain(moved) {\n        touch_rows::<P, E>(key_filter::<P>",
 "    let moved = old.filter(|old| new.as_ref() != Some(old));\n    for key in moved {\n        touch_rows::<P, E>(key_filter::<P>",
 "touch: true does not touch the parent a child belongs to"),
("insert-many-no-timestamps", "write.rs",
 "        let record = self.record_timestamps.unwrap_or(M::RECORD_TIMESTAMPS);\n        let mut rows = self.rows;",
 "        let record = self.record_timestamps.unwrap_or(false);\n        let mut rows = self.rows;",
 "insert_many leaves created_at / updated_at NULL"),
("update-skips-validation", "write.rs",
 "        if !skip_validation {\n            validation_phase::<M, E>(\n                &mut Draft::updating(&record, &mut sets).in_contexts(contexts),",
 "        if false && !skip_validation {\n            validation_phase::<M, E>(\n                &mut Draft::updating(&record, &mut sets).in_contexts(contexts),",
 "validations run on create but not on update"),
("update-skips-updated-at", "write.rs",
 "        if !no_touch && M::RECORD_TIMESTAMPS {\n            for updated_at in M::UPDATED_AT.iter().copied() {\n                if !sets.iter().any(|(name, _)| *name == updated_at) {\n                    sets.push((\n                        updated_at,\n                        Node::Bind(stamp_bind::<M>(updated_at, db.now())),",
 "        if false && !no_touch && M::RECORD_TIMESTAMPS {\n            for updated_at in M::UPDATED_AT.iter().copied() {\n                if !sets.iter().any(|(name, _)| *name == updated_at) {\n                    sets.push((\n                        updated_at,\n                        Node::Bind(stamp_bind::<M>(updated_at, db.now())),",
 "an update does not move updated_at"),
("uniqueness-scope-ignored", "write.rs",
 "    for name in spec.scope {\n        let Some(value) = draft.__effective(name) else {",
 "    for name in spec.scope.iter().skip(1) {\n        let Some(value) = draft.__effective(name) else {",
 "validates uniqueness scope: the scope column is left out of the query"),
("uniqueness-includes-self", "write.rs",
 "    if let Some((key, bind)) = draft.record().and_then(Model::__key_bind) {",
 "    if let Some((key, bind)) = draft.record().and_then(Model::__key_bind).filter(|_| false) {",
 "the uniqueness query does not exclude the record being saved"),
("savepoint-error-released", "exec.rs",
 "                let _ = savepoint.rollback().await;\n                Err(error)",
 "                let _ = savepoint.commit().await;\n                Err(error)",
 "a nested transaction that fails is released instead of rolled back to"),
("savepoint-rollback-only-ignored", "exec.rs",
 "                if savepoint.rollback_only.load(Ordering::Relaxed) {\n                    savepoint.rollback().await?;",
 "                if false && savepoint.rollback_only.load(Ordering::Relaxed) {\n                    savepoint.rollback().await?;",
 "a savepoint marked rollback-only is released, keeping its writes"),
("transaction-commits-after-error", "exec.rs",
 "                open.close(\"ROLLBACK\", tx.rollback()).await.ok();\n                Err(e)",
 "                open.close(\"COMMIT\", tx.commit()).await.ok();\n                Err(e)",
 "a transaction whose statement failed is committed, keeping the earlier writes"),
("eager-load-duplicate-parent-keys", "load.rs",
 "                    groups.entry(key).or_default().push((target, value));",
 "                    let group = groups.entry(key).or_default();\n                    group.clear();\n                    group.push((target, value));",
 "eager loading keeps only the last child of each parent"),
("default-scope-dropped-by-relation-scope", "load.rs",
 "            (a, b) if replace => crate::query::merge_terms(a, b),",
 "            (a, b) if replace => b.or(a),",
 "a relation that has a scope of its own drops the target's default scope (soft-deleted rows return)"),
("default-scope-not-on-relations", "load.rs",
 "    if M::SCOPED {\n        hop_scope_of(M::__default_scope",
 "    if false && M::SCOPED {\n        hop_scope_of(M::__default_scope",
 "soft-deleted rows leak through preload, join and exists on a relation"),
("count-skips-default-scope", "model.rs",
 "        async move { crate::query::count_rows::<E>(Query::<Self>::new().into_ast(), db).await }",
 "        async move { crate::query::count_rows::<E>(Query::<Self>::raw().into_ast(), db).await }",
 "Model::count ignores the default scope"),
("unscoped-keeps-default-scope", "model.rs",
 "    fn unscoped() -> Query<Self> {\n        Query::raw()",
 "    fn unscoped() -> Query<Self> {\n        Query::new()",
 "unscoped still applies the default scope"),
("composite-key-order-swapped", "model.rs",
 "        many => Node::Row(many.iter().map(|c| Node::column(table, c)).collect()),",
 "        many => Node::Row(many.iter().rev().map(|c| Node::column(table, c)).collect()),",
 "composite-key components are compared in reverse order"),
("decimal-precision-lost", "driver/sqlite.rs",
 "            Bind::Decimal(v) => query.bind(v.to_string()),",
 "            Bind::Decimal(v) => query.bind(v.round_dp(2).to_string()),",
 "a decimal is rounded to two places on the way into SQLite"),
("timestamp-offset-dropped", "driver/sqlite.rs",
 "                return Ok(Some(parsed.with_timezone(&chrono::Utc)));",
 "                return Ok(Some(parsed.naive_local().and_utc()));",
 "an RFC 3339 timestamp with an offset is read as UTC, ignoring the offset"),
]

# Re-aimed after the base moved (verify 61/63 rewrote these spots): class -> (old, new).
REAIM = {
"autosave-fk-not-written": (
 "        let inject = link_values::<R>(&one_hop::<R>(), &key);\n        let before = child.__stored().cloned();\n        let shape",
 "        let _ = &key;\n        let inject = Vec::new();\n        let before = child.__stored().cloned();\n        let shape"),
"belongs-to-key-not-copied": (
 "                values.extend(super::assoc::linked_sets::<R>(&hop, &saved));\n                Ok(())",
 "                let _ = (&hop, &saved);\n                Ok(())"),
"touch-parent-new-only-skipped": (
 "    let moved = old.filter(|old| new.as_ref() != Some(old));\n    for key in new.into_iter().chain(moved) {\n        touch_rows_with::<P, E>",
 "    let moved = old.filter(|old| new.as_ref() != Some(old));\n    for key in moved {\n        touch_rows_with::<P, E>"),
"savepoint-error-released": (
 "                savepoint.rollback().await.ok();\n                Err(error)",
 "                savepoint.commit().await.ok();\n                Err(error)"),
"transaction-commits-after-error": (
 "                if begun {\n                    open.close(\"ROLLBACK\", tx.rollback()).await.ok();\n                }\n                Err(e)",
 "                if begun {\n                    open.close(\"COMMIT\", tx.commit()).await.ok();\n                }\n                Err(e)"),
"default-scope-not-on-relations": (
 "    let mut scope = if M::SCOPED {\n        hop_scope_of(M::__default_scope",
 "    let mut scope = if false && M::SCOPED {\n        hop_scope_of(M::__default_scope"),
}
C = [(c, f, *REAIM.get(c, (o, n)), st) for (c, f, o, n, st) in C]

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.patch"):
        old.unlink()
    index = []
    for cls, rel, old, new, stmt in C:
        path = S + rel
        text = (ROOT / path).read_text()
        n = text.count(old)
        if n != 1:
            print(f"STALE {cls}: old text occurs {n} times in {path}"); continue
        mutated = text.replace(old, new)
        diff = "".join(difflib.unified_diff(text.splitlines(True), mutated.splitlines(True),
                                            f"a/{path}", f"b/{path}", n=3))
        (OUT / f"{cls}.patch").write_text(f"diff --git a/{path} b/{path}\n{diff}")
        index.append((cls, path, stmt))
    # bug-classes.toml
    lines = ["# KPI 8 hand-written defect classes (D227). One patch per class under patches/.\n",
             "# Regenerate: python3 research/orm-eval/state/kpi8/make_patches.py\n\n"]
    for cls, path, stmt in index:
        lines.append(f'[[class]]\nid = "{cls}"\nfile = "{path}"\npatch = "patches/{cls}.patch"\nstatement = "{stmt}"\n\n')
    (ROOT / "research/orm-eval/state/kpi8/bug-classes.toml").write_text("".join(lines))
    print(len(index), "patches")

main()
