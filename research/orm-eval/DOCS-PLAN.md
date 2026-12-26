# Docs: executable snippets (parked)

Goal: every code block in the ORM guides compiles and runs as part of building a docs version.

1. Each chapter (`*.md`) is included as a doctest module (`#[doc = include_str!(..)]`, gated by a `docs` feature), the same mechanism `docs/guide/` uses today.
2. Shared fixtures (bookstore models, schema, seed data) live in one hidden-prelude module; blocks hide setup with `# ` lines.
3. Each `sql` block sits under its Rust block and is checked against the statements captured (`capture_queries`) while that block runs. Mismatch fails the build.
4. Blocks meant to fail compilation use `compile_fail` with the expected error code.
5. The docs build runs `cargo test --doc --features docs` on Postgres and SQLite before rendering HTML; render is blocked on failure.
6. CI job on changes to `loco-orm/` or the guides.

Open items found while writing the guides:
- `find_by` adds `ORDER BY id` (Rails does not).
- Counter-cache increment has no `COALESCE`.
- Soft delete of a parent hard-deletes `dependent = delete` children.
- `exists()` can return duplicate rows (same as Rails `where.associated`); document it.
