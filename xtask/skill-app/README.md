The app the snippets of `skills/loco/` talk about: models, controllers, jobs and
views they name but do not define. `cargo xtask agent-skill-snippets` copies
these files over a fresh `loco new` app and compiles every snippet in it. See
`xtask/src/agent_skill/snippets.rs`.
