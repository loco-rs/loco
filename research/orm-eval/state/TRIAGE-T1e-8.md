# T1e shard 8 re-judge

Rows reviewed: 850 (25 files). Rows changed: 172. Lint: ok.

Old to new (count): port to deferred(association-collection-writes) 37, port to deferred(schema-reflection) 33,
port to deferred(association-scope) 20, port to na(R09) 11, port to na(R03) 11, port to deferred(collection-proxy) 11,
port to na(R12) 11 (UpdateManager), na(R16) to deferred(deprecated-associations) 10, port to compile-fail 9,
port to deferred(relation-merge) 4, association-writers to collection-proxy 3, port to eager-load-join 3,
port to query-constraints 2, autosave to association-collection-writes 2, port to na(R04) 2, habtm to na(R09) 1,
port to sti 1, na(R04) to na(R03) 1.

Patterns corrected: migration tests asserting schema/index reflection were port; Arel manager internals;
string conditions/joins/selects (R03); to_key/frozen/Marshal Ruby protocol (R09); `deprecated:` is its own deferred slug, not R16;
`<<`/delete/clear/ids= on through collections with a real join model (SPEC 5.2 PureJoin only); reads of associations on
unsaved or destroyed records are compile-fail; scoped-association tests are association-scope.

Unsure: has_many_through scoped-association vs eager-load-join split (joins(:assoc) rows left port); has_many `<<` on
plain has_many in persistence class-level tests left port; count_has_many_through_with_named_scope left port.
