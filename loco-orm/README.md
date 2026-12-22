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

Parts of this crate are ported from other projects; see
`THIRD-PARTY-NOTICES.md`.
