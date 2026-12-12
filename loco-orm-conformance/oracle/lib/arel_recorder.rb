# frozen_string_literal: true

# Arel recorder (PLAN §5.1). Loaded with `-r` before a Rails Arel test file.
#
# For every top-level Visitor#accept made by a ToSql-family visitor while a
# test runs, it records the test visitor's own output and re-renders the same
# node with the PostgreSQL, MySQL and SQLite visitors (each on a fresh
# SQLString collector and the test's own FakeRecord connection, so quoting is
# FakeRecord's: identifiers in double quotes, see support/fake_record.rb).

require_relative "oracle_common"
require "minitest"
require "active_support"
require "arel"

module Oracle
  # While `Thread.current[:oracle_bind_nil]` is set, an attribute without a relation reads as
  # `users`."id" so that a node built on `Attribute.new(nil, nil)` can be compiled.
  module BindNilAttribute
    def relation
      super || (Thread.current[:oracle_bind_nil] ? (Thread.current[:oracle_bind_table] ||= Arel::Table.new(:users)) : nil)
    end

    def name
      super || (Thread.current[:oracle_bind_nil] ? :id : nil)
    end
  end

  DIALECTS = {
    "postgresql" => "Arel::Visitors::PostgreSQL",
    "mysql" => "Arel::Visitors::MySQL",
    "sqlite" => "Arel::Visitors::SQLite",
  }.freeze

  class << self
    attr_reader :compiles, :raises, :asserted, :created

    def deep_copy(node)
      Marshal.load(Marshal.dump(node))
    rescue TypeError, ArgumentError
      node.clone
    end

    def on_test_start(_test)
      @compiles = []
      @raises = []
      @asserted = []
      @created = []
    end

    def on_test_end(_test, entry)
      entry["compiles"] = @compiles || []
      entry["raises"] = @raises unless @raises.nil? || @raises.empty?
      entry["assertions"] = @asserted unless @asserted.nil? || @asserted.empty?
      subjects = subjects_sql
      entry["subjects"] = subjects unless subjects.empty?
      @compiles = nil
      @raises = nil
      @asserted = nil
      @created = nil
    end

    # The Arel tables, attributes and managers a test built, each compiled as it stands at the end of
    # the test (a manager after its mutations): the subject of assertions on plain values (a name,
    # a list of froms, a boolean `==`). At most 8, in creation order.
    def subjects_sql
      Thread.current[:oracle_node_ser] = true
      (@created || []).first(8).filter_map do |o|
        ser(o)
      end.map { |h| h.merge("observed" => "node_sql") }
    ensure
      Thread.current[:oracle_node_ser] = false
    end

    # The MySQL and SQLite visitors mutate the node they render (they add a
    # LIMIT to an OFFSET-only select), so each dialect renders a deep copy, on
    # a pristine FakeRecord connection (tests may count calls on their own).
    def render_dialect(klass_name, node)
      render_once(klass_name, node)
    rescue StandardError, NotImplementedError => e
      out = { "error" => e.class.name, "message" => e.message.to_s[0, 300] }
      # An attribute built as `Attribute.new(nil, nil)` cannot compile: also record the node with
      # such attributes bound to `Table.new(:users)` (name `id` when nil) as `bound_sql`.
      begin
        Thread.current[:oracle_bind_nil] = true
        out["bound_sql"] = render_once(klass_name, node)["sql"]
      rescue StandardError, NotImplementedError
        nil
      ensure
        Thread.current[:oracle_bind_nil] = false
      end
      out
    end

    def render_once(klass_name, node)
      copy = deep_copy(node)
      visitor = Object.const_get(klass_name).new(FakeRecord::Connection.new)
      { "sql" => visitor.accept(copy, Arel::Collectors::SQLString.new).value }
    end
  end

  module AcceptHook
    def accept(object, collector = nil)
      return super if Thread.current[:oracle_arel_busy] || Oracle.current.nil? || !is_a?(Arel::Visitors::ToSql)

      Thread.current[:oracle_arel_busy] = true
      begin
        line, at = Oracle.call_site
        own = { "visitor" => self.class.name, "collector" => collector.class.name }
        begin
          result = super
          own["value"] = Oracle.ser(result.respond_to?(:value) ? result.value : result)
        rescue StandardError, NotImplementedError => e
          own["error"] = e.class.name
          own["message"] = e.message.to_s[0, 300]
          raise
        ensure
          dialects = Oracle::DIALECTS.transform_values { |k| Oracle.render_dialect(k, object) }
          c = Oracle.compiles
          c << {
            "occurrence" => c.size,
            "line" => line,
            "at" => at,
            "node" => object.class.name,
            "own" => own,
            "dialects" => dialects,
          } if c
        end
        result
      ensure
        Thread.current[:oracle_arel_busy] = false
      end
    end
  end
end

# `assert_raises` blocks (Nodes::BoundSqlLiteral.new refusing its binds raises
# before any visitor runs): record the exception class and message Rails raised.
module Oracle
  module RaisesHook
    def assert_raises(*exp, **kw, &blk)
      line, at = Oracle.call_site
      err = nil
      begin
        err = super
      ensure
        list = Oracle.raises
        if list && err.is_a?(Exception)
          list << { "occurrence" => list.size, "line" => line, "at" => at,
                    "expected" => exp.map { |e| e.respond_to?(:name) ? e.name : e.to_s },
                    "error" => err.class.name, "message" => err.message.to_s[0, 300] }
        end
      end
      err
    end
  end
end

# Value assertions (assert_equal, must_be_kind_of, ...): arel traces record SQL only, so these land
# in a separate `assertions` list ({line, at, occurrence, kind, expected, value, passed}). An Arel
# node, attribute, table or manager inside an argument is recorded as the SQL of the node, whole,
# on every dialect ({"__node": class, "sql": {dialect: sql}}); an assertion holding one carries
# `"observed": "node_sql"` so it is reported apart from Rails' own assertions.
module Oracle
  module NodeSer
    def node_like?(v)
      v.is_a?(Arel::Nodes::Node) || v.is_a?(Arel::Attributes::Attribute) || v.is_a?(Arel::Table) ||
        v.is_a?(Arel::TreeManager)
    end

    def ser_other(v, depth)
      return super unless Thread.current[:oracle_node_ser] && node_like?(v)

      node = v.is_a?(Arel::TreeManager) ? v.ast : v
      Thread.current[:oracle_arel_busy] = true
      sql = Oracle::DIALECTS.transform_values { |k| Oracle.render_dialect(k, node) }
      Thread.current[:oracle_saw_node] = true
      { "__node" => v.class.name, "sql" => sql }
    ensure
      Thread.current[:oracle_arel_busy] = false
    end
  end
  singleton_class.prepend(NodeSer)

  module ValueHook
    SHAPES = {
      assert_equal: :eq, refute_equal: :eq, assert_same: :eq, refute_same: :eq,
      assert_kind_of: :cls, assert_instance_of: :cls, refute_kind_of: :cls,
      assert_nil: :one, refute_nil: :one, assert: :one, refute: :one,
      assert_empty: :one, refute_empty: :one,
      assert_includes: :eq, refute_includes: :eq, assert_operator: :oper, refute_operator: :oper,
      assert_match: :eq, refute_match: :eq,
    }.freeze

    SHAPES.each do |meth, shape|
      define_method(meth) do |*args, **kw, &blk|
        list = Oracle.asserted
        return super(*args, **kw, &blk) if list.nil? || Oracle.current.nil? || Thread.current[:oracle_value_busy]

        Thread.current[:oracle_value_busy] = true
        line, at = Oracle.call_site
        rec = { "line" => line, "at" => at, "occurrence" => list.count { |a| a["line"] == line }, "kind" => meth.to_s }
        begin
          Thread.current[:oracle_node_ser] = true
          Thread.current[:oracle_saw_node] = false
          case shape
          when :eq then rec["expected"], rec["value"] = Oracle.ser(args[0]), Oracle.ser(args[1])
          when :cls
            rec["expected"], rec["value"] = { "__class" => args[0].name }, { "__class" => args[1].class.name }
            rec["subject"] = Oracle.ser(args[1])
          when :oper then rec["value"], rec["expected"] = Oracle.ser(args[0]), [Oracle.ser(args[1]), Oracle.ser(args[2])]
          else rec["value"] = Oracle.ser(args[0])
          end
          rec["observed"] = "node_sql" if Thread.current[:oracle_saw_node]
          Thread.current[:oracle_node_ser] = false
          super(*args, **kw, &blk)
          rec["passed"] = true
        rescue Minitest::Assertion
          rec["passed"] = false
          raise
        ensure
          Thread.current[:oracle_node_ser] = false
          Thread.current[:oracle_value_busy] = false
          list << rec
        end
      end
    end
  end
end

module Oracle
  module Created
    def initialize(*args, **kw, &blk)
      super
      list = Oracle.created
      if list && Oracle.current && !Thread.current[:oracle_arel_busy] && !Thread.current[:oracle_value_busy] && list.size < 64
        list << self
      end
    end
  end
end

Arel::Attributes::Attribute.prepend(Oracle::BindNilAttribute)
[Arel::SelectManager, Arel::InsertManager, Arel::UpdateManager, Arel::DeleteManager, Arel::Table, Arel::Attributes::Attribute].each { |k| k.prepend(Oracle::Created) }
Arel::Visitors::Visitor.prepend(Oracle::AcceptHook)
Minitest::Test.prepend(Oracle::ValueHook)
Minitest::Test.prepend(Oracle::RaisesHook)
Minitest::Test.prepend(Oracle::TestTracking)
Minitest.after_run { Oracle.write!("kind" => "arel") }
