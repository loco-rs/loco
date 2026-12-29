---
title: FAQ
description: Answers to frequently asked questions.
sidebar:
  order: 2
---

<details>
<summary>How can I automatically reload code?</summary>

Install [cargo-watch](https://crates.io/crates/cargo-watch) (`cargo install cargo-watch`), then:

```
$ cargo loco watch
```

Or use [watchexec](https://crates.io/crates/watchexec-cli):

```
$ watchexec --notify -r -- cargo loco start
```

</details>
<br/>
<details>
<summary>Do I have to have `cargo` to run tasks or other things?</summary>
You don't have to run things through `cargo` but in development it's highly recommended. If you build `--release`, your binary contains your code and Loco's command line, and `cargo` or Rust is not needed: `./myapp-cli start`. It reads `config/` from disk, so ship that folder with it.
</details>

<br/>

<details>
<summary>Is this production ready?</summary>

Loco reached 1.0 in July 2026, marking its first stable release, but its roots are older. It's almost a rewrite of `Hyperstackjs.io`, and Hyperstack is based on an internal Rails-like framework which is production ready.

Loco builds on Axum, Tower, sqlx and other established crates. Its ORM, loco-orm, is its own and new in 2.0.

As with any framework, evaluate Loco against your application's requirements and report issues if they arise.

</details>

<br/>
<details>
<summary>Adding Custom Middleware in Loco</summary>
Loco is compatible with Axum middlewares. Attach a `tower::Layer` to a route or a scope with `layer(..)`, or implement `MiddlewareLayer` and add it to the whole app in `Hooks::middleware`; see <a href="/docs/how-to/add-middleware">Add middleware</a>.
</details>

<br/>

<details>
<summary>Injecting Custom State or Layers in Loco?</summary>
Routes go in `src/routes.rs`, and a layer on one of them or on a scope is `layer(..)` there. A service for your handlers goes in the `SharedStore`; read it with the `Service` extractor.

`Hooks::before_routes` and `Hooks::after_routes` are for an Axum `Router` you already have. The routes of the first run inside Loco's middleware, those added in the second outside it, and `cargo loco routes` lists neither.
</details>

<br/>
