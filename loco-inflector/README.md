# loco-inflector

English pluralisation and singularisation with the rules of Active Support
(Ruby on Rails).

```rust
use loco_inflector::{pluralize, singularize};

assert_eq!(pluralize("category"), "categories");
assert_eq!(singularize("people"), "person");
```

Part of [Loco](https://loco.rs). The rules are ported from Rails; see
`THIRD-PARTY-NOTICES.md`.
