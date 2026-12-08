# TRIAGE-AT-A: attribute_methods (D254)

Files moved to scope "in": attribute_methods_test.toml, attribute_methods/read_test.toml, attribute_methods/time_zone_converter_test.toml. All 142 rows triaged (no `untriaged` left; TOML parses). Oracle: every test passed on SQLite and Postgres (136 of 137 ran; the MySQL-only row is not in the traces), so no `dialects` field was set. Decision is D254, or D205 plus a `spec:12.<n>` tag for every na(R17).

## Counts

| status | attribute_methods_test (137) | read_test (2) | time_zone_converter_test (3) | total |
|---|---|---|---|---|
| port | 26 | 0 | 1 | 27 |
| compile-fail | 10 | 0 | 0 | 10 |
| na(R02) | 5 | 0 | 0 | 5 |
| na(R04) | 14 | 0 | 0 | 14 |
| na(R09) | 27 | 0 | 1 | 28 |
| na(R11) | 13 | 2 | 0 | 15 |
| na(R15) | 1 (MySQL-only, tag spec:mysql-only) | 0 | 0 | 1 |
| na(R16) | 1 | 0 | 0 | 1 |
| na(R17) | 25 (spec:12.20 x15, 12.32 x8, 12.1 x2) | 0 | 1 (12.20) | 26 |
| deferred(attribute-predicates) | 12 | 0 | 0 | 12 |
| deferred(partial-select) | 2 | 0 | 0 | 2 |
| deferred(custom-attribute-type) | 1 | 0 | 0 | 1 |

## Rules applied
- port: typed field read or changeset write (read_attribute / write_attribute / aliases as a second const), `Json<T>` for serialized `content`, `COLUMNS` for column_names / attribute_names, composite-key and `id_value` reads, dirty setting-to-itself (precedent D163).
- compile-fail: unknown or nonexistent attribute (NoMethodError, UnknownAttribute, MissingAttribute on an unselected column of a projection), non-hash to `attributes=`, `alias_attribute` whose target is not a column (in_database method, enum method, association, manual method). Each needs a trybuild probe.
- na(R17) 12.20: time zone conversion on read (TimeWithZone, `Time.zone`, time_zone_aware_types, skip_time_zone_conversion). 12.32: Ruby subclassing and accessor override with `super` (abstract class, STI subclass alias, multi-level subclass). 12.1: attributes come from the struct, never from the database (no schema-cache queries, no table-missing case).
- na(R04): before_type_cast, string-to-typed coercion ("false", "", "ABC", Time into a Date column), `came_from_user?`.
- na(R09): inspect and attribute_for_inspect, respond_to?, freeze, YAML dump, Ruby method override / privacy, `instance_method_already_implemented?`. na(R02): attribute_method_prefix / suffix / affix and the method_missing thread-safety rows. na(R11): string- or symbol-named dynamic attribute API (attribute_aliases reflection, define/undefine_attribute_methods, `read_attribute(nil)`, `accessed_fields`, `attributes_for_database`, YAML-coded `read_attribute_for_database`). na(R16): alias deprecation row.
- deferred(attribute-predicates): `attr?` and `attribute_present?` (nil / blank / 0 / empty JSON are false), also on transient and `find_by_sql` computed values. Not in SPEC.
- deferred(partial-select): a model read with a column subset (`attribute_names` of `select("id")`, writing an unselected attribute). Slug taken from GAPS-PP.
- deferred(custom-attribute-type): `attribute :x, :epoch_timestamp` user type (slug from GAPS-PP).

## Unsure rows
- attribute_methods__test_attribute_present, test_attribute_present_with_booleans (rb:159, 171): deferred(attribute-predicates) vs a plain Option check (port).
- Predicate rows rb:561-655, 740, 746: same slug. 655 (custom_field) also writes to a find_by_sql virtual value, which has no writer.
- rb:582 boolean_attribute_predicate: R04 (string casts "f", "false") vs attribute-predicates.
- rb:441, rb:1352: deferred(partial-select), while rb:472 (read of an unselected attribute) is compile-fail on a projection; consistent only if partial records never get built.
- rb:322 attributes_for_database (R11) could be port (row binds round trip of a Json column).
- rb:252 respond_to? with a custom primary key: R09, though the key read is portable.
- rb:777 write nil to a tz-aware time: port (tz incidental); rb:1092 and rb:1102 differ (1102 R17 12.32 for the abstract class setup, 1092 port).
- rb:48/58/73/113 (`attribute_aliases` reflection, the automatic `id_value` alias): R11, since D61 dropped R10.
- rb:1117 (`instance methods defined on base class`): R11; could be R09.
- rb:1503 deprecation row: R16; rb:126-129 (`title_was` overrides): R09.
- rb:1329 attribute_method?: R11; could be compile-fail.
- Time-zone rows rb:793-960 and tz converter rb:20 are R17 12.20 with no port attempted; D163 ported the dirty-tracking tz rows with UTC instants, so the "saved/reloaded" ones (rb:853, 924) could be ports.
- time_zone_converter rb:45 (dirty tracking with fixed date): port by the D163 precedent.

## Rails error classes in assert_raises (for mappings.toml)
ActiveModel::MissingAttributeError, ActiveModel::UnknownAttributeError, ActiveRecord::UnknownAttributeError, ActiveRecord::DangerousAttributeError, ArgumentError, NoMethodError (the last two are Ruby builtins; ArgumentError appears in the set-attributes and alias_attribute rows).
