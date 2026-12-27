# loco-orm-sqlite-ffi

The few calls to the SQLite C API that [`loco-orm`](https://docs.rs/loco-orm)
needs, kept apart so that `loco-orm` itself has no `unsafe` code. Do not depend
on this crate directly.
