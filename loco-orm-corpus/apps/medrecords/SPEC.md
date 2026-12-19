# medrecords (KPI 17 round, D1118)

Patient and physician records. Written from the guide alone; the Rails twin is `ruby/run.rb`.
(The brief called this app `clinic`; unit SA's `apps/clinic` already exists, so this one is `medrecords`.)

Tables: `people` (STI on `kind`: Patient, Physician; deterministic-encrypted `ssn`; `visits_count`,
`notes_count` counter caches), `visits` (enum `status`, `fee_cents`, `lock_version`, `notes_count`),
`notes` (polymorphic `noteable`: a Patient, stored as its STI base `Person`, or a Visit),
`conditions`, `diagnoses` (the join; `active`).

Steps: M01 STI, M02 encrypted lookup + uniqueness, M03 counter caches, M04 polymorphic notes,
M05 has_many through with scopes, M06 enum + validations, M07 callback order and halt,
M08 optimistic locking, M09 find_each / find_in_batches, M10 integrity.

Encryption: Loco derives keys with HKDF, Rails with PBKDF2, so the stored `people.ssn` ciphertext
differs by design (documented in `encryption.rs`). The table dump masks that one column
(`scripts/corpus_diff.py`, RACY entry `medrecords`); every step compares decrypted values and lookups.
