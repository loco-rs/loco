# frozen_string_literal: true

class SampleTest < ActiveRecord::TestCase
  def test_plain
  end

  test "declared with   spaces" do
  end

  test("concatenated " \
       "name here") do
  end

  def self.test_not_a_test; end

  class Inner < ActiveRecord::TestCase
    def test_plain; end
  end

  %w(m).each { |m| define_method("test_dyn_#{m}") { } }

  %w(m).each do |m|
    class_eval <<~RUBY
      def helper; end

      def test_evaled_#{m}_x
      end
    RUBY
  end
end
