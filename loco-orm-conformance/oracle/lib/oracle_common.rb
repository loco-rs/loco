# frozen_string_literal: true

# Shared pieces of the oracle recorders: test tracking, the fixed value
# serializer, and trace output. Loaded with `-r` before a Rails test file.
#
# Environment:
#   ORACLE_OUT      where the trace is written when the process exits (required):
#                   a JSON file, or for the Arel run a directory (one file per test file)
#   ORACLE_AR_ROOT  absolute path of the pinned activerecord/ directory (required)
#   ORACLE_FILE     the test file path relative to ORACLE_AR_ROOT; when unset, each
#                   test is attributed to the file that defines its method

require "json"
require "time"
require "bigdecimal"
require "date"
require "set"
require "fileutils"

module Oracle
  OUT     = ENV.fetch("ORACLE_OUT")
  AR_ROOT = ENV.fetch("ORACLE_AR_ROOT")
  FILE    = ENV["ORACLE_FILE"]

  class << self
    attr_accessor :current        # the running Minitest::Test instance, or nil
    attr_reader :tests            # test id => result hash

    def reset!
      @tests = {}
      @dup_ids = Set.new
      @current = nil
    end

    # Rails sometimes defines two tests with the same class and name (e.g. two
    # `describe "#eq_all"` blocks in arel/attributes/attribute_test.rb). Those
    # ids get "@<definition line>" appended so neither is lost.
    def store(entry)
      id = entry["id"]
      if (prev = @tests.delete(id))
        prev["id"] = "#{id}@#{prev["line"]}"
        @tests[prev["id"]] = prev
        @dup_ids << id
      end
      entry["id"] = "#{id}@#{entry["line"]}" if @dup_ids.include?(id)
      @tests[entry["id"]] = entry
    end

    def rel(path)
      path.start_with?(AR_ROOT + "/") ? path.delete_prefix(AR_ROOT + "/") : path
    end

    def method_location(test)
      test.class.instance_method(test.name).source_location
    rescue NameError
      nil
    end

    # The file a test is attributed to (relative to activerecord/).
    def test_file(test)
      return FILE if FILE
      loc = method_location(test)
      loc ? rel(loc[0]) : "unknown"
    end

    def test_id(test)
      "#{test_file(test)}::#{test.class.name}##{test.name}"
    end

    # Line that defines the running test method (in whatever file defines it).
    def test_line(test)
      loc = method_location(test)
      loc && loc[1]
    end

    # Frames of the current stack that lie in the running test's file:
    # [innermost line, outermost line]. Innermost is the statement itself
    # (e.g. the assert call); outermost is the line in the test body.
    def call_site(locations = caller_locations(1))
      t = current
      return [nil, nil] unless t
      abs = File.expand_path(test_file(t), AR_ROOT)
      # A test of a shared module (json_shared_test_cases.rb, D265) is defined in another file.
      defined_in = (t.method(t.name).source_location&.first rescue nil)
      abs = File.expand_path(defined_in) if defined_in && defined_in.start_with?(AR_ROOT)
      mine = locations.select { |l| l.absolute_path == abs }
      return [nil, nil] if mine.empty?
      [mine.first.lineno, mine.last.lineno]
    end

    # ---- the fixed serializer (PLAN §5.1) ---------------------------------
    # Scalars, arrays and hashes pass through; a record becomes its attribute
    # hash; times become UTC ISO-8601; anything else is {"__opaque": Class}.
    def ser(v, depth = 0)
      return { "__opaque" => "depth" } if depth > 8
      case v
      when nil, true, false, Integer then v
      when String then ser_string(v)
      when Float
        v.finite? ? v : { "__float" => v.to_s }
      when Symbol then { "__sym" => v.to_s }
      when BigDecimal then { "__decimal" => v.to_s("F") }
      when Rational then { "__rational" => v.to_s }
      when Time then v.getutc.iso8601(6)
      when DateTime then v.to_time.getutc.iso8601(6)
      when Date then v.iso8601
      when Array then v.map { |x| ser(x, depth + 1) }
      when Hash
        if v.keys.any? { |k| !k.is_a?(String) && k.inspect.match?(/0x\h{6,}/) }
          # keys whose inspect holds an object address: ordered [key, value] pairs instead
          { "__pairs" => v.map { |k, x| [ser(k, depth + 1), ser(x, depth + 1)] } }
        else
          v.each_with_object({}) { |(k, x), h| h[k.is_a?(String) ? k : k.inspect] = ser(x, depth + 1) }
        end
      when Set then { "__set" => v.map { |x| ser(x, depth + 1) } }
      when Range then { "__range" => [ser(v.begin, depth + 1), ser(v.end, depth + 1), v.exclude_end?] }
      when Class, Module then { "__class" => v.name }
      when Regexp then { "__regexp" => v.source, "options" => v.options }
      when Proc then { "__proc" => v.source_location&.last, "lambda" => v.lambda? }
      when Exception then { "__exception" => v.class.name, "message" => v.message.to_s[0, 500] }
      else
        ser_other(v, depth)
      end
    end

    # Strings that are valid UTF-8 (or plain ASCII) pass through; binary data
    # (BLOB columns, non-UTF-8 bytes) becomes {"__binary": base64}.
    def ser_string(v)
      return v if v.encoding == Encoding::UTF_8 && v.valid_encoding?
      return v.dup.force_encoding(Encoding::UTF_8) if v.ascii_only?
      if v.encoding != Encoding::BINARY && v.valid_encoding?
        begin
          return v.encode(Encoding::UTF_8)
        rescue EncodingError
          nil
        end
      end
      { "__binary" => [v].pack("m0") }
    end

    def ser_other(v, depth)
      if defined?(ActiveSupport::TimeWithZone) && v.is_a?(ActiveSupport::TimeWithZone)
        v.utc.iso8601(6)
      elsif defined?(ActiveSupport::Duration) && v.is_a?(ActiveSupport::Duration)
        { "__duration" => v.iso8601 }
      elsif defined?(ActiveRecord::Base) && v.is_a?(ActiveRecord::Base)
        { "__record" => v.class.name, "attributes" => ser(v.attributes, depth + 1) }
      elsif defined?(ActiveRecord::Reflection::MacroReflection) && v.is_a?(ActiveRecord::Reflection::MacroReflection)
        { "__reflection" => v.macro.to_s, "name" => v.name.to_s, "active_record" => v.active_record&.name }
      elsif defined?(ActiveRecord::Result) && v.is_a?(ActiveRecord::Result)
        { "__result" => { "columns" => v.columns, "rows" => ser(v.rows, depth + 1) } }
      elsif defined?(ActiveModel::Errors) && v.is_a?(ActiveModel::Errors)
        { "__errors" => ser(v.to_hash, depth + 1) }
      elsif defined?(IPAddr) && v.is_a?(IPAddr)
        { "__ipaddr" => v.to_s }
      elsif defined?(ActiveModel::Type::Value) && v.is_a?(ActiveModel::Type::Value)
        # D3694: a type object is compared by its class (the registries hand out the registered one).
        { "__type" => v.class.name }
      elsif v.is_a?(Struct)
        { "__struct" => object_label(v.class), "members" => ser(v.to_h.transform_keys(&:to_s), depth + 1) }
      elsif !v.instance_variables.empty? && ![BasicObject, Kernel, Object].include?(v.class.instance_method(:==).owner)
        # D3694: an object with its own `==` (the type test doubles) is compared by its state.
        { "__object" => object_label(v.class),
          "ivars" => v.instance_variables.to_h { |i| [i.to_s, ser(v.instance_variable_get(i), depth + 1)] } }
      else
        { "__opaque" => v.class.name }
      end
    rescue StandardError => e
      { "__opaque" => v.class.name, "serialize_error" => e.class.name }
    end

    # A class's name, or `anonymous#N` for a class without one (N counts the anonymous classes of the running
    # test in the order they are first serialised; `Struct.new(:args)` in a test body has no name).
    def object_label(klass)
      return klass.name if klass.name

      @anon_labels ||= {}
      @anon_labels[klass] ||= "anonymous##{@anon_labels.size + 1}"
    end

    def reset_object_labels
      @anon_labels = {}
    end

    def opaque?(v)
      case v
      when Hash then v.key?("__opaque") || v.each_value.any? { |x| opaque?(x) }
      when Array then v.any? { |x| opaque?(x) }
      else false
      end
    end

    # Last line of defence before JSON: any string not routed through ser
    # (SQL text, failure messages) is made JSON-safe the same way.
    def scrub(v)
      case v
      when String then ser_string(v)
      when Array then v.map { |x| scrub(x) }
      when Hash then v.to_h { |k, x| [scrub(k).to_s, scrub(x)] }
      else v
      end
    end

    def payload(file, tests, extra)
      scrub({
        "file" => file,
        "ruby" => RUBY_VERSION,
        "activerecord" => (defined?(ActiveRecord::VERSION) ? ActiveRecord::VERSION::STRING : nil),
        "tests" => tests.sort_by { |t| t["id"] },
      }.merge(extra))
    end

    # One JSON file (ORACLE_FILE set), or one file per test file under the
    # ORACLE_OUT directory, mirroring the test path with .json appended.
    def write!(extra = {})
      if FILE
        File.write(OUT, JSON.pretty_generate(payload(FILE, @tests.values, extra)) + "\n")
      else
        @tests.values.group_by { |t| t["id"].split("::", 2).first }.each do |file, tests|
          path = File.join(OUT, file.delete_prefix("test/cases/arel/").sub(/\.rb\z/, ".json"))
          FileUtils.mkdir_p(File.dirname(path))
          File.write(path, JSON.pretty_generate(payload(file, tests, extra)) + "\n")
        end
      end
    end
  end
  reset!

  # Wraps Minitest::Test#run so the recorder knows which test is running and
  # how it ended in Rails itself.
  module TestTracking
    def run
      # A test run from inside another test (fixtures_test's nested test case):
      # its assertions belong to the test being recorded, which stays current and lists the inner test.
      if Oracle.current
        return Oracle.respond_to?(:on_nested_test) ? Oracle.on_nested_test(self) { super } : super
      end

      run_tracked { super }
    end

    def run_tracked
      Oracle.current = self
      Oracle.on_test_start(self) if Oracle.respond_to?(:on_test_start)
      result = yield
      id = Oracle.test_id(self)
      outcome = if result.skipped? then "skip"
                elsif result.passed? then "pass"
                elsif result.error? then "error"
                else "fail"
                end
      entry = {
        "id" => id,
        "class" => self.class.name,
        "name" => name,
        "line" => Oracle.test_line(self),
        "outcome" => outcome,
      }
      unless outcome == "pass"
        f = result.failures.first
        entry["message"] = f.message.to_s.lines.first(3).join[0, 400] if f
      end
      Oracle.on_test_end(self, entry) if Oracle.respond_to?(:on_test_end)
      Oracle.store(entry)
      result
    ensure
      Oracle.current = nil
    end
  end
end
