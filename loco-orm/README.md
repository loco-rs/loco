# loco-orm

The ORM of [Loco](https://loco.rs): typed models, queries, relations,
validations, callbacks, migrations and fixtures over SQLite and PostgreSQL,
modelled on Rails' Active Record.

A Loco app gets it through `loco_rs::orm` and does not depend on this crate
directly. The guide is in
[`loco-orm/docs/guide`](https://github.com/loco-rs/loco/tree/master/loco-orm/docs/guide).

## Features

- `sqlite`, `postgres`: the database drivers. At least one is required.
- `yaml`, `msgpack`: column coders that read what Rails wrote.
- `encryption`: encrypted columns.
- `fixtures`: test data from YAML files.
- `console`: the scripting engine behind `cargo loco console`.

All but `console` are on by default. MySQL is not supported.

The guide's code samples are doctests. In a checkout of the repository,
`cargo test -p loco-orm --doc --all-features` runs them.

## Benchmark

The benchmark in
[`loco-orm-bench`](https://github.com/loco-rs/loco/tree/master/loco-orm-bench)
compares loco-orm with SeaORM, Diesel and plain sqlx, so it depends on them. It is
a separate workspace that is not published: nothing you install depends on SeaORM
or Diesel.

Its behaviour is tested with tests ported from Rails 8.1. [SCOPE.md](https://github.com/loco-rs/loco/blob/master/loco-orm-conformance/SCOPE.md) lists which of
Rails' tests are ported and which are not, with the reason.

Parts of this crate are ported from other projects; see
`THIRD-PARTY-NOTICES.md`.
