# KPI 9 trial 9 (MG): harder self-contained tasks, guide-only fresh Sonnet solver

Each task is its own cargo test target (`tests/newcomer9_NN/main.rs`), at least 3 assertions
(solver wrote 2-7). Scored per task. Scratch crates are not committed.

First compile as written: **1/12** (only 09 STI compiled). Nine of the failures were one class.

| Class | Tasks | Cause | Fix |
|---|---|---|---|
| C1 `id: Id<Self>` rejected by `#[model]` (E0277/E0308 from the macro) | 01 02 03 06 07 08 10 11 12 | basics §1 says the key is `Id<Self>` but the macro only took `Id<Model>` | macro now rewrites `Self` in field types (D756); the guide examples use it |
| C2 `find_by` answers `Option` (E0609 no field on `Option<..>`) | 04 | documented in basics §460 but the solver did not read it | repaired with `.unwrap()`; §460 stays the pointer |
| C3 key provider paths and `Encryptor::new(&EncryptionConfig)` (E0425/E0405/E0308) | 05 | encryption.md named `StaticKeyProvider` without its module and never showed how an `Encryptor` is built | encryption.md §1 gains two compiled examples |
| C4 write helper bound `E: Executor` (E0277 "read-only executor") | 10 | helper must be `&impl Transact` | repaired; §460 shows it, error hint names it |
| C5 scope named like a column (E0592) | 11 | `Article::published` is the column | querying §15 note plus compiled example |

After the macro fix (C1) with no further edits: **8/12 (67%)** pass unchanged (01 02 03 06 07 08 09 12).
After one repair each for 04 05 10 11: **12/12**. Target (>=85% first-try) NOT met.
