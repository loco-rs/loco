The app the Rust blocks of `website/src/content/docs/` talk about: models,
controllers, jobs and views they name but do not define. `cargo run -p xtask --
docs-snippets [page]` copies `xtask/skill-app` and then these files over a fresh
`loco new` app and compiles every block in it.

- A block that imports `loco_rs::prelude::*` and is all items is read as a whole
  file: it must import what it uses.
- Any other block gets the names in `contexts.txt`, whose head explains the format.
- A block that cannot stand alone says why with `no-syntax-check="..."` after
  `rust`; it is compiled only when a context names it.
