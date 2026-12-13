# Verify 147 (batch 2, base 419b5d018, 2026-12-13): RED on loco-orm's own tests

Rails conformance: 9,494 of 9,494 applicable pass, 0 fail (sqlite, sqlite-rev and postgres all 8,905 tests ok).
Guide 483 ok, macros ok. loco_rs: the same 122 Redis/OAuth failures per DB as before.

loco-orm's own tests, the fix list (owner in brackets):
1. [XK] Tests went missing: PG 2,309 tests counted against 2,713 in verify 146, SQLite 100 against 199. 52 binaries ran.
   Find the ~400 tests that no longer run (a module not declared in a grp_*/main.rs, or a cfg).
2. [XK] grp_misc: 35 kpi12_* tests fail together (kpi12_elock 10, kpi12_migrate 7, kpi12_misc 4, kpi12_ctx 3,
   kpi12_preload 3, kpi12_rel 3, kpi12_sshape 3, kpi12_stream 2, the last with "no such table: ks_notes").
   Shared state in one process: move them back to standalone binaries, or give each its own database/files.
3. [XK] grp_e3_filter/enc_rows_primitives.rs:179: the "different ciphertexts" test compares one byte
   (Some([201]) == Some([201])), a 1-in-256 flake. Compare the whole ciphertext.
4. [XC] grp_d1838_dy/d262_features.rs:85 and :137: D262 says long IN lists are written as literals; D3795 now
   renders `= ANY(CAST($1 AS bigint[]))` / `text[]`. Reconcile: either keep D262's literal rendering where it
   applies, or supersede D262 with a decision and update the two tests.
5. [XC] src/render/mut_tests.rs:126 bind_limit_boundary_postgres fails (both runs). This failing lib test also
   stops cargo-mutants ("cargo test failed in an unmutated tree"), so KPI 5 has no number yet.
6. [XF] grp_xf_z1/xf_statements.rs:124 still asserts D1901 ("writes are not prepared on the server"); D3780
   changed that on purpose. Update the test to D3780's rule (the Rails registry unchanged, the driver prepares).
7. [XH] grp_xf_z1/xi_error_size.rs:19: `Error` is 120 bytes (limit 104) after the error.rs split. Box the payload
   of the variant that grew it.
8. [XB + XF] be_fault_telemetry.rs:73 pg_upsert_many_cancelled_while_blocked: StatementTimeout{by: Server}
   unwrapped; kpi15_faults2.rs:388 cancelled_insert_many_is_all_or_nothing took 63.6 s. Both are cancellation
   of multi-row writes on PG; check D3780 (prepared writes) and the upsert path together.
