# frozen_string_literal: true

# ActiveModel assertion recorder. Loaded by bin/run_am.rb after Rails'
# activemodel/test/cases/helper and before the test file.
#
# It writes the same record per assertion as ar_recorder.rb, without the SQL
# (there is no database), and adds:
#   errors       when the asserted value is an ActiveModel::Errors: every error in order,
#                {attribute, type, message, full_message}
#   validations  the `valid?`/`validate` calls since the previous top-level assertion of the
#                test: {model, valid, errors}, errors in the same form

require_relative "assertion_recorder"

module Oracle
  module AMRecorder
    def on_test_start(test)
      super
      @validations = []
    end

    def on_test_end(test, entry)
      super
      entry.delete("trailing_statements")
      entry.delete("schema_queries")
      @validations = nil
    end

    def on_validation(model, valid)
      return if @validations.nil? || Thread.current[:oracle_quiet]
      # The messages are read when the assertion ends: a test may be watching `generate_message`.
      @validations << [model, valid, model.errors.objects.dup] if @validations.size < 200
    end

    def fill(rec, shape, kind, args, kw, result, inner, passed)
      super
      rec.delete("statements")
      asserted = shape == :act2 ? args[1] : args[0]
      rec["errors"] = error_list(asserted.objects) if asserted.is_a?(ActiveModel::Errors)
      seen, @validations = @validations, []
      return if seen.nil? || seen.empty?
      rec["validations"] = seen.map do |model, valid, errors|
        { "model" => object_label(model.class), "valid" => valid, "errors" => error_list(errors) }
      end
    end

    def error_list(errors)
      errors.map do |e|
        {
          "attribute" => e.attribute.to_s,
          "type" => quiet_ser(e.type),
          "message" => text_of { e.message },
          "full_message" => text_of { e.full_message },
        }
      end
    end

    def text_of
      Thread.current[:oracle_quiet] = true
      ser(yield)
    rescue StandardError => e
      { "__raised" => e.class.name }
    ensure
      Thread.current[:oracle_quiet] = false
    end

    def ser_other(v, depth)
      case v
      when ActiveModel::Error
        { "__error" => { "class" => v.class.name, "attribute" => v.attribute.to_s, "type" => ser(v.type, depth + 1),
                         "options" => ser(v.options, depth + 1), "message" => text_of { v.message },
                         "full_message" => text_of { v.full_message } } }
      when ActiveModel::Name
        { "__model_name" => %i[name singular plural element collection singular_route_key route_key param_key i18n_key]
          .to_h { |k| [k.to_s, v.public_send(k).to_s] } }
      when ActiveModel::Errors, ActiveModel::Type::Value, Struct then super
      else
        test_object?(v) ? test_object(v, depth) : super
      end
    end

    # An object of a class the tests define (test/models, the test file, an anonymous class): its attributes, or its
    # instance variables without the bookkeeping of the validations.
    def test_object?(v)
      return false if BasicObject === v && !(Object === v)
      name = v.class.name
      return true if name.nil?
      file, = Object.const_source_location(name)
      file.to_s.start_with?(File.join(AR_ROOT, "test"))
    rescue NameError
      false
    end

    INTERNAL = %i[@errors @validation_context @context_for_validation @mutations_from_database @mutations_before_last_save].freeze

    def test_object(v, depth)
      return { "__model" => object_label(v.class), "nested" => true } if depth > 3
      state = if v.respond_to?(:attributes) && v.method(:attributes).arity.zero?
        v.attributes
      else
        (v.instance_variables - INTERNAL).to_h { |i| [i.to_s.delete_prefix("@"), v.instance_variable_get(i)] }
      end
      { "__model" => object_label(v.class), "attributes" => ser(state, depth + 1) }
    end

    def payload(file, tests, extra)
      out = super
      out.to_h { |k, v| k == "activerecord" ? ["activemodel", ActiveModel::VERSION::STRING] : [k, v] }
    end
  end
  singleton_class.prepend(AMRecorder)

  module ValidationTracking
    def valid?(...)
      super.tap { |ok| Oracle.on_validation(self, ok) }
    end

    def validate(...)
      super.tap { |ok| Oracle.on_validation(self, ok) }
    end
  end
end

ActiveModel::Validations.prepend(Oracle::ValidationTracking)
ActiveSupport::TestCase.prepend(Oracle.hook_module(Oracle::KINDS.keys))
ActiveModel::TestCase.prepend(Oracle.hook_module(Oracle::KINDS.keys))
Minitest::Test.prepend(Oracle.hook_module(Oracle::KINDS.keys))
Minitest::Test.prepend(Oracle::TestTracking)
Minitest.after_run { Oracle.write!("kind" => "activemodel") }
