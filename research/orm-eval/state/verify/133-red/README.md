# Verify 133 (base 472d66f9d): red at V3

V0-V2 pass. This includes the compile check that verify 132 failed on; that
was fixed in 471b25d78. V3 has 8 failures, all routed:

- conformance sqlite-rev: strict_loading habtm eager-load x2. The value Rails
  recorded depends on scan order. XF serves that check as a skip under
  reverse-unordered selects.
- conformance sqlite-rev: xq_relation_inspect x3 (Relation#inspect rows).
  These depend on row order under reversed scans. Routed to XQ.
- conformance sqlite + rev: migration__change_schema add_column_with_postgresql_datetime_type.
  A PG-only row runs on SQLite. Routed to XL.
- loco-orm sqlite: crypto_messages serializer_detects_a_payload_that_is_not_base64
  and serializer_detects_random_json_data. These expect Error Encoding and now
  get Decryption after the message-serializer change. Routed to XB.

Raw output is kept outside the repo (scratchpad verify133-raw).
