# frozen_string_literal: true

# ActiveRecord assertion recorder (PLAN §5.1). Loaded by bin/run_ar.rb after
# Rails' cases/helper (which connects and loads the test schema) and before
# the test file.
#
# For every top-level assertion made while a test runs it records:
#   line        innermost frame in the test file (the assert statement)
#   at          outermost frame in the test file (the line in the test body)
#   occurrence  n-th time this (test, line) asserted, 0-based (loops, helpers)
#   kind        the assertion method, normalised (assert_not_nil -> refute_nil)
#   value       the actual value, through Oracle.ser
#   expected    the expected/argument side, through Oracle.ser, where there is one
#   inner       values of assertions made inside it (assert_difference's
#               assert_equal, assert_queries_count's count, ...)
#   passed      whether it passed in Rails
#   opaque      true when value/expected/inner holds an {"__opaque": ...}
#   statements  {sql, name, binds?, cached?} seen on sql.active_record since the
#               previous top-level assertion of the same test (SCHEMA queries
#               excluded; query-cache hits included with cached: true)

require_relative "oracle_common"
require_relative "typed_values"

module Oracle
  # kind => how to read the actual value and expected side from the arguments.
  #   :act2  -> expected = args[0], value = args[1]
  #   :act1  -> value = args[0]
  #   :incl  -> value = args[0] (collection), expected = args[1]
  #   :cls   -> expected = args[0] (class), value = class of args[1]
  #   :match -> expected = args[0] (matcher), value = args[1]
  #   :oper  -> value = args[0], expected = [op, args[2]]
  #   :pred  -> value = predicate name; outcome is the record
  #   :block -> value comes from the block / inner assertions
  KINDS = {
    assert_equal: :act2, refute_equal: :act2, assert_not_equal: :act2,
    assert_same: :act2, refute_same: :act2, assert_not_same: :act2,
    assert_in_delta: :act2, refute_in_delta: :act2, assert_not_in_delta: :act2,
    assert_in_epsilon: :act2, refute_in_epsilon: :act2, assert_not_in_epsilon: :act2,
    assert: :act1, refute: :act1, assert_not: :act1,
    assert_nil: :act1, refute_nil: :act1, assert_not_nil: :act1,
    assert_empty: :act1, refute_empty: :act1, assert_not_empty: :act1,
    assert_includes: :incl, refute_includes: :incl, assert_not_includes: :incl,
    assert_kind_of: :cls, refute_kind_of: :cls, assert_not_kind_of: :cls,
    assert_instance_of: :cls, refute_instance_of: :cls, assert_not_instance_of: :cls,
    assert_match: :match, refute_match: :match, assert_no_match: :match,
    assert_operator: :oper, refute_operator: :oper, assert_not_operator: :oper,
    assert_predicate: :pred, refute_predicate: :pred, assert_not_predicate: :pred,
    assert_respond_to: :pred, refute_respond_to: :pred, assert_not_respond_to: :pred,
    assert_raises: :block, assert_raise: :block, assert_nothing_raised: :block,
    assert_difference: :block, assert_no_difference: :block,
    assert_changes: :block, assert_no_changes: :block,
    assert_queries_count: :block, assert_no_queries: :block,
    assert_queries_match: :block, assert_no_queries_match: :block,
    assert_throws: :block,
    assert_column: :pred, assert_no_column: :pred,
  }.freeze

  ALIASES = {
    assert_not_equal: :refute_equal, assert_not_same: :refute_same,
    assert_not_in_delta: :refute_in_delta, assert_not_in_epsilon: :refute_in_epsilon,
    assert_not: :refute, assert_not_nil: :refute_nil, assert_not_empty: :refute_empty,
    assert_not_includes: :refute_includes, assert_not_kind_of: :refute_kind_of,
    assert_not_instance_of: :refute_instance_of, assert_no_match: :refute_match,
    assert_not_operator: :refute_operator, assert_not_predicate: :refute_predicate,
    assert_not_respond_to: :refute_respond_to, assert_raise: :assert_raises,
  }.freeze

  class << self
    attr_reader :assertions, :statements, :schema_queries

    def on_test_start(_test)
      @assertions = []
      @nested = []
      @statements = []
      @schema_queries = 0
      @occ = Hash.new(0)
      reset_object_labels
    end

    # A test run by the test being recorded: which of the recorded assertions are its own.
    def on_nested_test(test)
      first = @assertions.size
      result = yield
      @nested << { "name" => test.name, "line" => Oracle.test_line(test), "first" => first,
                   "count" => @assertions.size - first }
      result
    end

    def on_test_end(_test, entry)
      entry["assertions"] = @assertions || []
      entry["nested"] = @nested unless @nested.empty?
      entry["trailing_statements"] = (@statements || []).size
      entry["schema_queries"] = @schema_queries || 0
      @assertions = nil
      @statements = nil
    end

    def next_occurrence(line)
      n = @occ[line]
      @occ[line] += 1
      n
    end

    def drain_statements
      s = @statements || []
      @statements = []
      s
    end

    # Serialization must not run queries or log statements. Relations that are
    # not loaded are recorded by their SQL rather than loaded here, so the
    # recorder never changes what the test itself executes.
    def quiet_ser(v)
      Thread.current[:oracle_quiet] = true
      ser(v)
    ensure
      Thread.current[:oracle_quiet] = false
    end
  end

  module ARSer
    # A WhereClause as the SQL of its predicate (inline values; "" when empty). Rails compares
    # clauses with ==, which Loco observes as the rendered condition.
    def where_clause_sql(v)
      ast = v.ast
      return "" if ast.nil? || v.empty?
      ActiveRecord::Base.lease_connection.unprepared_statement { ast.to_sql }
    rescue StandardError => e
      "<#{e.class}>"
    end

    # A column definition as its comparable parts (`==` compares exactly these).
    def column_parts(v)
      parts = {
        "name" => v.name, "sql_type" => v.sql_type, "type" => v.type.to_s, "null" => v.null,
        "default" => ser(v.default), "default_function" => v.default_function,
        "comment" => v.comment, "collation" => v.collation, "limit" => v.limit,
        "precision" => v.precision, "scale" => v.scale
      }
      # Each adapter's column has its own way to number rows (a PostgreSQL one has no `auto_increment?`).
      parts["auto_increment"] = v.auto_increment? if v.respond_to?(:auto_increment?)
      parts["serial"] = v.serial? if v.respond_to?(:serial?)
      parts["identity"] = v.identity? if v.respond_to?(:identity?)
      parts["rowid"] = v.rowid if v.respond_to?(:rowid)
      parts["generated_type"] = v.instance_variable_get(:@generated_type)&.to_s if v.instance_variable_defined?(:@generated_type)
      parts["virtual"] = v.virtual? if v.respond_to?(:virtual?)
      parts["hidden"] = v.hidden? if v.respond_to?(:hidden?)
      parts
    end

    # An Arel node as its compiled SQL (inline values) and, for a node with children (And, Or...),
    # each child the same way; a child that is not a node (an arbitrary object) is its class.
    def arel_node?(v)
      defined?(Arel::Nodes::Node) && (v.is_a?(Arel::Nodes::Node) || v.is_a?(Arel::Attributes::Attribute) || v.is_a?(Arel::Table))
    end

    def node_parts(v, depth)
      out = { "__node" => v.class.name }
      out["sql"] = begin
        ActiveRecord::Base.lease_connection.unprepared_statement { v.to_sql }
      rescue StandardError => e
        { "error" => e.class.name }
      end
      if v.respond_to?(:children) && v.children.is_a?(Array) && depth < 4
        out["children"] = v.children.map { |c| arel_node?(c) ? node_parts(c, depth + 1) : ser(c, depth + 1) }
      end
      out
    end

    def ser_other(v, depth)
      return node_parts(v, depth) if arel_node?(v)

      if defined?(ActiveRecord::ConnectionAdapters::Column) && v.is_a?(ActiveRecord::ConnectionAdapters::Column)
        return { "__column" => v.class.name, "parts" => column_parts(v) }
      end

      if defined?(ActiveRecord::Relation::WhereClause) && v.is_a?(ActiveRecord::Relation::WhereClause)
        return { "__where_clause" => where_clause_sql(v) }
      end

      rel = (defined?(ActiveRecord::Relation) && v.is_a?(ActiveRecord::Relation)) ||
            (defined?(ActiveRecord::Associations::CollectionProxy) && v.is_a?(ActiveRecord::Associations::CollectionProxy))
      if rel
        if v.loaded?
          { "__relation" => v.model.name, "records" => ser(v.records, depth + 1) }
        else
          sql = begin
            v.to_sql
          rescue StandardError
            nil
          end
          { "__relation" => v.model.name, "unloaded_sql" => sql }
        end
      else
        super
      end
    end
  end
  singleton_class.prepend(ARSer)

  # Builds a module wrapping the named assertion methods.
  def self.hook_module(names)
    Module.new do
      KINDS.slice(*names).each do |meth, shape|
      kind = ALIASES.fetch(meth, meth).to_s
      define_method(meth) do |*args, **kw, &blk|
        frame = Thread.current[:oracle_assert]
        if Oracle.current.nil? || Oracle.assertions.nil?
          return super(*args, **kw, &blk)
        end
        # The hook is prepended to both ActiveSupport::TestCase and
        # ActiveRecord::TestCase (methods from modules included in the latter,
        # e.g. QueryAssertions, sit between the two). A call that already went
        # through one hook carries a marker and passes the second untouched.
        if Thread.current[:oracle_chain] == meth
          return super(*args, **kw, &blk)
        end
        if frame
          # Nested: the outer assertion owns the record; keep the inner value.
          if (shape == :act2 || shape == :act1 || shape == :oper) && frame[:inner].size < 50
            v = shape == :act2 ? args[1] : args[0]
            frame[:inner] << { "kind" => kind, "value" => Oracle.quiet_ser(v) }
          end
          return Oracle.chain(meth) { super(*args, **kw, &blk) }
        end

        line, at = Oracle.call_site
        rec = { "line" => line, "occurrence" => Oracle.next_occurrence(line), "kind" => kind }
        rec["at"] = at if at != line
        me = { inner: [] }
        Thread.current[:oracle_assert] = me
        passed = true
        result = nil
        begin
          result = Oracle.chain(meth) { super(*args, **kw, &blk) }
        rescue Minitest::Assertion => e
          passed = false
          rec["failure"] = e.message.to_s.lines.first.to_s[0, 300]
          raise
        rescue Exception => e # rubocop:disable Lint/RescueException
          passed = false
          rec["error"] = e.class.name
          raise
        ensure
          Thread.current[:oracle_assert] = nil
          begin
            Oracle.fill(rec, shape, kind, args, kw, result, me[:inner], passed)
          rescue Exception => e # rubocop:disable Lint/RescueException
            # The recorder must never change a test's outcome.
            rec["recorder_error"] = "#{e.class}: #{e.message.to_s[0, 200]}"
            rec["opaque"] = true
          end
          Oracle.assertions << rec if Oracle.assertions
        end
        result
      end
      end
    end
  end

  class << self
    # Marks the call as travelling down the super chain to the real method, so
    # the second hook passes it through. Assertions the method makes itself have
    # other names and are seen as nested. Restored on the way out.
    def chain(meth)
      prev = Thread.current[:oracle_chain]
      Thread.current[:oracle_chain] = meth
      yield
    ensure
      Thread.current[:oracle_chain] = prev
    end

    def fill(rec, shape, kind, args, kw, result, inner, passed)
      case shape
      when :act2
        rec["expected"] = quiet_ser(args[0])
        rec["value"] = quiet_ser(args[1])
        # `a == b` as a boolean for column definitions (their `==` compares several attributes)
        if args[0].is_a?(ActiveRecord::ConnectionAdapters::Column) && args[1].is_a?(ActiveRecord::ConnectionAdapters::Column)
          rec["equal"] = (args[0] == args[1])
        end
      when :act1
        rec["value"] = quiet_ser(args[0])
      when :incl
        rec["value"] = quiet_ser(args[0])
        rec["expected"] = quiet_ser(args[1])
      when :cls
        rec["expected"] = quiet_ser(args[0])
        rec["value"] = { "__class" => args[1].class.name }
      when :match
        m = args[0]
        rec["expected"] = m.is_a?(Regexp) ? { "__regexp" => m.source } : quiet_ser(m)
        rec["value"] = quiet_ser(args[1])
      when :oper
        rec["value"] = quiet_ser(args[0])
        rec["expected"] = [quiet_ser(args[1]), args.size > 2 ? quiet_ser(args[2]) : nil]
      when :pred
        rec["expected"] = args[1].is_a?(Symbol) || args[1].is_a?(String) ? args[1].to_s : nil
        rec["value"] = passed
      when :block
        rec["expected"] = block_expected(kind, args, kw)
        rec["value"] = if kind == "assert_raises"
                         result.is_a?(Exception) ? quiet_ser(result) : nil
                       elsif kind == "assert_nothing_raised"
                         quiet_ser(result)
                       end
      end
      Typed.apply(rec, args, result, passed, inner)
      rec["inner"] = inner unless inner.empty?
      rec["passed"] = passed
      rec["opaque"] = true if opaque?(rec["value"]) || opaque?(rec["expected"]) || opaque?(inner)
      rec["statements"] = drain_statements
    end

    def block_expected(kind, args, kw)
      exprs = args.map do |a|
        case a
        when Proc then { "__proc" => a.source_location&.last }
        when Class, Module then { "__class" => a.name }
        when Regexp then { "__regexp" => a.source }
        else quiet_ser(a)
        end
      end
      h = { "args" => exprs }
      kw.each { |k, v| h[k.to_s] = v.is_a?(Proc) ? { "__proc" => v.source_location&.last } : quiet_ser(v) }
      h
    end

    def on_sql(payload)
      return if @statements.nil? || Thread.current[:oracle_quiet]
      if payload[:name] == "SCHEMA"
        @schema_queries += 1
        return
      end
      binds = payload[:type_casted_binds]
      binds = binds.call if binds.respond_to?(:call)
      entry = { "sql" => payload[:sql].to_s, "name" => payload[:name] }
      entry["binds"] = quiet_ser(binds) if binds.is_a?(Array) && !binds.empty?
      entry["cached"] = true if payload[:cached]
      @statements << entry if @statements.size < 2000
    rescue StandardError
      nil
    end
  end
end

# Postgres sequences are not rolled back with the test transaction, so the id a
# freshly created row gets depends on which tests ran before. The Rust harness
# starts every test from fresh fixtures with each fixture table's sequence at
# MAX(id)+1 (loco-orm-conformance/src/db.rs, Cx::tx). Rewind every integer-id
# sequence the same way after Rails has loaded the fixtures (D139).
module Oracle
  module SequenceReset
    def before_setup
      super
      Oracle.reset_sequences
    end
  end

  class << self
    def reset_sequences
      Thread.current[:oracle_quiet] = true
      ActiveRecord::Base.with_connection { |conn| reset_sequences_on(conn) }
    ensure
      Thread.current[:oracle_quiet] = false
    end

    def reset_sequences_on(conn)
      return unless conn.adapter_name == "PostgreSQL"
      conn.select_rows(<<~SQL).each do |(t)|
        SELECT c.relname FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid
        WHERE c.relkind IN ('r', 'p') AND c.relnamespace = current_schema()::regnamespace
          AND a.attname = 'id' AND a.attnum > 0 AND NOT a.attisdropped
          AND a.atttypid IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
        ORDER BY c.relname
      SQL
        q = conn.quote_table_name(t)
        conn.execute("SELECT setval(pg_get_serial_sequence(#{conn.quote(q)}, 'id'), " \
                     "(SELECT COALESCE(MAX(\"id\"), 0) + 1 FROM #{q}), false)")
      end
    end
  end
end
ActiveSupport::TestCase.prepend(Oracle::SequenceReset)

ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  Oracle.on_sql(payload)
end

ActiveSupport::TestCase.prepend(Oracle.hook_module(Oracle::KINDS.keys))
ActiveRecord::TestCase.prepend(Oracle.hook_module(Oracle::KINDS.keys))
Minitest::Test.prepend(Oracle.hook_module(Oracle::KINDS.keys))
Minitest::Test.prepend(Oracle::TestTracking)
Minitest.after_run do
  conn = ActiveRecord::Base.connection_pool.db_config
  Oracle.write!("kind" => "activerecord", "adapter" => conn.adapter)
end
