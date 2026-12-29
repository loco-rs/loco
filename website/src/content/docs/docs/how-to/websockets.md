---
title: Add websockets / realtime
description: Loco has no built-in websocket layer — wire up realtime with an external Axum-compatible crate like socketioxide.
sidebar:
  order: 17
---

Goal: add realtime, bidirectional communication (chat, live updates, notifications) to a Loco app.

If the server only needs to push HTML changes to open pages (new comments, status changes), you may not need a websocket at all. See [Live page updates](/docs/how-to/live-updates), which uses Turbo Streams over server-sent events.

Loco doesn't ship a built-in websocket abstraction. Because a Loco app compiles down to a real `axum::Router<AppContext>` (see [Coming from Axum](/docs/explanation/coming-from-axum)), any Axum-compatible websocket layer mounts onto it the same way it would onto a hand-rolled Axum app — there's no Loco-specific API to learn for this, and no Loco-specific limitation either.

## Chat room example

For a worked example using [socketioxide](https://github.com/Totodore/socketioxide), see the [`loco-rs/chat-rooms`](https://github.com/loco-rs/chat-rooms) reference app. It shows a full chat-room implementation wired into a Loco router, but it is written for an older Loco (0.13) and does not compile with 2.0: read it for the socket code, and see [Upgrade from 1.x to 2.0](/docs/extras/upgrades#upgrade-from-1x-to-20) for the rest.

If you need something other than socketioxide, look for any crate that integrates with `axum::Router` (raw `axum::extract::ws`, which needs the `ws` feature of `axum` in your `Cargo.toml`, `socketioxide`, etc.) and mount it the same way you'd [add a controller](/docs/how-to/add-controller) — as routes on the app's `Router`.

## Limits

Loco's limits on slow clients (`server.timeouts`) end where the websocket begins, so a quiet socket stays open. Three things are up to you:

- **Dead connections.** Send a ping now and then and close a socket that does not answer. Without it, a client that vanished keeps its connection.
- **Message size.** `axum::extract::ws` accepts messages of 64 MB. Lower it: `ws.max_message_size(64 * 1024).on_upgrade(..)`.
- **Shutdown.** The server does not wait for open websockets when it stops. Close them in [`Hooks::on_shutdown`](/docs/reference/hooks) if clients should hear about it.

A websocket counts towards `server.max_connections`.
