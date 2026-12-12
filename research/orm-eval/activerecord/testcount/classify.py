import re, sys, subprocess, collections, os
root = sys.argv[1]  # .../ext/rails/activerecord/test/cases
# per-file counts: grep -cE '^\s*def test_' and grep -cE "^\s*test ['\"]"
def count(pat):
    out = subprocess.run(["grep", "-rcE", pat, "--include=*.rb", "."], cwd=root, capture_output=True, text=True).stdout
    return {l.rsplit(":", 1)[0][2:]: int(l.rsplit(":", 1)[1]) for l in out.splitlines()}
d = count(r"^\s*def test_"); t = count(r"^\s*test ['\"]")
RULES = [
 ("associations", r"^(associations/|associations_test|autosave_association|nested_attributes_test|habtm_|counter_cache|association_route|reflection_test|strict_loading|delegated_type|inverse)"),
 ("callbacks", r"^(callbacks_test|transaction_callbacks|nested_attributes_with_callbacks|suppressor)"),
 ("transactions", r"^(transactions_test|transaction_isolation|transaction_instrumentation)"),
 ("migrations/schema", r"^(migration/|migration_test|migrator_test|invertible_migration|multi_db_migrator|schema_dumper|schema_loading|active_record_schema|comment_test|column_definition|tasks/|view_test)"),
 ("validations", r"^(validations/|validations_test)"),
 ("finders/relation/querying", r"^(relation/|relation_test|relations_test|finder_|calculations|batches|scoping/|null_relation|excluding|annotate|arel/|sanitize|bind_parameter|query_cache|explain|asynchronous_queries|statement_cache|shuffle_unordered|unsafe_raw_sql|table_metadata|query_logs|query_intent|column_alias|result_test|fast_path)"),
 ("persistence/dirty", r"^(persistence/|persistence_test|dirty_test|timestamp_test|touch_later|insert_all|create_or_find_by|locking_test|custom_locking|dup_test|clone_test|readonly_test|defaults_test|primary_keys|signed_id|secure_token|token_for|normalized_attribute)"),
]
OTHER = [
 ("other: adapters/connections/pools", r"^(adapters/|connection_|adapter_|pooled_connections|reaper|database_|multiple_db|primary_class|shard_|disconnected|invalid_connection|unconnected|prepared_statement|base_prevent_writes|adapter_prevent_writes|hot_compatibility|test_databases|query_intent)"),
 ("other: attributes/types", r"^(attribute|attributes_test|type/|type_caster/|types_test|type_test|numeric_data|date_|date_test|time_precision|binary_test|boolean_test|enum_test|json_attribute|serialized_attribute|store_test|multiparameter|aggregations|forbidden_attributes|filter_attributes|key_test)"),
 ("other: encryption", r"^encryption/"),
 ("other: fixtures/test helpers", r"^(fixture|fixtures_test|test_fixtures|test_case|assertions/)"),
 ("other: serialization", r"^(json_|yaml_|marshal_|message_pack|serialization_test|coders/)"),
]
areas = collections.defaultdict(lambda: [0, 0, 0]); files_by = collections.defaultdict(list)
for f in sorted(set(d) | set(t)):
    n1, n2 = d.get(f, 0), t.get(f, 0)
    if n1 + n2 == 0: continue
    area = next((a for a, r in RULES if re.match(r, f)), None) or next((a for a, r in OTHER if re.match(r, f)), "other: misc")
    areas[area][0] += n1; areas[area][1] += n2; areas[area][2] += 1; files_by[area].append(f"{f}({n1+n2})")
tot = [0, 0, 0]
for a in sorted(areas, key=lambda a: (a.startswith("other"), a)):
    v = areas[a]; tot = [x + y for x, y in zip(tot, v)]
    print(f"{a:40s} files={v[2]:4d} def_test_={v[0]:6d} test_\"={v[1]:5d} total={v[0]+v[1]:6d}")
print(f"{'TOTAL':40s} files={tot[2]:4d} def_test_={tot[0]:6d} test_\"={tot[1]:5d} total={tot[0]+tot[1]:6d}")
if len(sys.argv) > 2:
    for a in sorted(files_by): print(f"\n## {a}\n" + " ".join(files_by[a]))
