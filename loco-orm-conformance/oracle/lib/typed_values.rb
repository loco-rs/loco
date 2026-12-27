# frozen_string_literal: true

# D402: typed values for assertions whose recorded value is an opaque Ruby
# object or an environment-specific string (an IndexDefinition, a log line with
# a timestamp and an absolute path, a Struct, a PG::Result ...).
#
# TYPED maps [test-id regexp, assertion line] to a proc(args, result, passed)
# returning {"value" => ..., "expected" => ...} (either key optional). Oracle.fill
# applies it after the generic read, re-serialises through quiet_ser and sets
# "typed": true. Anything not listed here is recorded exactly as before.
module Oracle
  module Typed
    LOG_PREFIX = /^\w, \[[^\]]*\]\s+\w+ -- : /
    ABS_RB = %r{(?:/[^\s:()]*)?/([^/\s:()]+\.rb):\d+}

    def self.norm_log(s)
      s.to_s.lines.map { |l| l.sub(LOG_PREFIX, "").gsub(ABS_RB, '\1:<line>') }.join
    end

    def self.names(list) = Array(list).map { |r| r.name.to_s }
    def self.fields(o) = o.respond_to?(:to_a) ? o.to_a : o
    def self.bases(list) = Array(list).map { |f| File.basename(f.to_s) }
    def self.binds(list) = Array(list).map { |b| [b.name.to_s, b.value_before_type_cast] }

    # Several objects, or one, each as `one` gives it.
    def self.each_or_one(v, &one) = v.is_a?(Array) ? v.map(&one) : one.call(v)
    def self.keys(v) = each_or_one(v) { |k| { "secret" => k.secret.unpack1("H*"), "public_tags" => k.public_tags.to_h } }
    def self.pools(v) = each_or_one(v) { |p| { "role" => p.role.to_s, "shard" => p.shard.to_s } }
    def self.patterns(list) = list.map { |p| [p.prefix, p.suffix] }

    TRUE = ->(_a, _r, _p) { { "value" => true } }
    WARN = "The association DATS::Car#deprecated_tires is deprecated, the method deprecated_tires was invoked (deprecation_test.rb:<line>:in"

    TABLE = {
      [/encryption\/key_provider_test/, [16, 17, 21, 35, 43]] =>
        ->(a, _r, _p) { { "value" => keys(a[1]), "expected" => keys(a[0]) } },
      [/encryptable_record_test.*encryption errors when saving|encryptable_record_test.*encryption_errors_when_saving/, 169] =>
        ->(a, _r, _p) { { "value" => a[0].call } },
      [/connection_handler_test.*test_connection_pools/, 279] =>
        ->(a, _r, _p) { { "value" => pools(a[1]), "expected" => pools(a[0]) } },
      [/connection_handlers_multi_db_test/, 309] =>
        ->(a, _r, _p) { a.first(2).map { |l| l.map { |p| pools(p).merge("database" => p.db_config.database) } }.then { |e, v| { "value" => v, "expected" => e } } },
      [/connection_handlers_multi_db_test/, [323, 324, 326]] =>
        ->(a, _r, _p) { { "value" => pools(a[1]), "expected" => pools(a[0]) } },
      [/connection_handlers_multi_pool_config_test/, [40, 43]] =>
        ->(a, _r, _p) { { "value" => pools(a[1]), "expected" => pools(a[0]) } },
      [/attribute_methods_test.*unrelated_classes_should_not_share_attribute_method_matchers/, 109] =>
        ->(a, _r, _p) { { "value" => patterns(a[1]), "expected" => patterns(a[0]) } },
      [/aggregations_test.*redefinition_reflections_should_differ/, 183] =>
        ->(a, _r, _p) { { "value" => a[1].class_name.to_s, "expected" => a[0].class_name.to_s } },
      [/deprecation_test.*::Warn(Backtrace|)Mode/, 38] =>
        ->(a, _r, _p) { { "value" => norm_log(a[1]).lines.first.to_s.chomp[0, WARN.size], "expected" => WARN, "inner" => :norm_match } },
      [/deprecation_test.*::WarnBacktraceMode/, 152] =>
        ->(a, _r, _p) { { "value" => norm_log(a[0]).lines.grep(/^\t/).first.to_s.sub(/:in\b.*/m, ":in"), "expected" => "\tdeprecation_test.rb:<line>:in", "inner" => :norm_log } },
      [/bind_parameter_test.*test_binds_are_logged/, 145] =>
        ->(a, _r, _p) { { "value" => binds(a[1]), "expected" => binds(a[0]) } },
      [/migration\/index_test.*(fallback_to_short_name|long_index_names|matching_database_limit)/, [82, 122, 166]] =>
        ->(a, _r, _p) { { "value" => !!a[0] } },
      [/reflection_test.*ReflectionTest#test_chain$/, 370] =>
        ->(a, _r, _p) { { "value" => names(a[1]), "expected" => names(a[0]) } },
      [/transaction_instrumentation_test.*(not_triggered_for_ordinary_nested|triggered_for_requires_new)/, 29] => TRUE,
      [/transaction_instrumentation_test.*(not_triggered_for_ordinary_nested|triggered_for_requires_new)/, 49] => TRUE,
      [/transaction_instrumentation_test.*(not_triggered_for_ordinary_nested|triggered_for_requires_new)/, :len] =>
        ->(a, _r, _p) { { "value" => a[1].length, "expected" => a[0].length } },
      [/serialized_attribute_test.*(test_serialized_attribute(@\d+)?$|via_select_method)/, :fields] =>
        ->(a, _r, _p) { { "value" => fields(a[1]), "expected" => fields(a[0]) } },
      [/serialized_attribute_test.*test_serialize_with_coder/, 315] =>
        ->(a, _r, _p) { { "value" => a[1].foo, "expected" => a[0].foo } },
      [/migration_test.*test_copying_migrations_(without_timestamps|with_timestamps|preserving_magic_comments)$/, :base] =>
        ->(a, _r, _p) { { "value" => bases(a[1]), "expected" => bases(a[0]) } },
      [/(change_schema_test|migration_test).*(if_exists_nothing_raised|drop_index_by_name|drop_index_from_table_named_values|create_table_with_if_not_exists_true|create_table_with_indexes_and_if_not_exists_true)/, :nothing] =>
        ->(_a, _r, _p) { { "value" => true } },
      # The key column is `key_number`, whose PostgreSQL sequence is not rewound per test (only `id` columns are),
      # so the key depends on the test order.
      [/primary_keys_test.*test_customized_primary_key_auto_assigns_on_save/, :sequence_key] =>
        ->(a, _r, _p) { { "value" => a[0] == a[1], "expected" => true } }
    }.freeze

    # Selector for the rows that share a regexp but not a line: :len = the
    # assert_equal rows, :fields = Struct rows, :base = filename rows,
    # :nothing = assert_nothing_raised rows, an Array = any of those lines.
    def self.match?(sel, rec)
      case sel
      when Integer then rec["line"] == sel
      when Array then sel.include?(rec["line"])
      when :len then rec["kind"] == "assert_equal"
      when :fields then rec["kind"] == "assert_equal" && [47, 50, 62, 65, 325].include?(rec["line"])
      when :base then rec["kind"] == "assert_equal" && [1659, 1703, 1763].include?(rec["line"])
      when :sequence_key then rec["line"] == 108 && ActiveRecord::Base.connection_db_config.adapter == "postgresql"
      when :nothing then rec["kind"] == "assert_nothing_raised" && ActiveRecord::Base.connection_db_config.adapter == "postgresql"
      else true
      end
    end

    def self.lookup(test_id, rec)
      TABLE.each { |(re, sel), pr| return pr if re.match?(test_id) && match?(sel, rec) }
      nil
    end

    def self.apply(rec, args, result, passed, inner)
      return unless Oracle.current
      pr = lookup(Oracle.test_id(Oracle.current), rec)
      return unless pr
      out = pr.call(args, result, passed)
      rec["value"] = Oracle.quiet_ser(out["value"]) if out.key?("value")
      rec["expected"] = Oracle.quiet_ser(out["expected"]) if out.key?("expected")
      inner.each { |i| i["value"] = norm_log(i["value"]) if i["value"].is_a?(String) } if out["inner"] == :norm_log
      # The position of a match in a log line moves with the number of digits of the process id.
      inner.each { |i| i["value"] = true if i["value"].is_a?(Integer) } if out["inner"] == :norm_match
      rec["typed"] = true
    end
  end
end
