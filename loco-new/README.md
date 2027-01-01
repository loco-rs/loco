# loco

The command that creates [Loco](https://loco.rs) apps. Loco is Rust on Rails.

```sh
cargo install loco
loco new
```

`loco new` asks for a name and for what to build:

* an app with pages rendered on the server
* an app with a separate client-side frontend
* an app with Inertia: React pages, routed on the server
* a REST API
* a lightweight service: controllers and views, no database
* `Advanced`, which asks about each part

Apps with a database run on SQLite or PostgreSQL. Background jobs run in the process, or on a queue in the database or in Redis.

To answer without prompts, pass the options: see `loco new --help`.

The new app is built for the version of Loco that came with this command. Run `cargo install loco` again to get the newest one. An existing app is upgraded as the [upgrade guide](https://loco.rs/docs/extras/upgrades) describes.
