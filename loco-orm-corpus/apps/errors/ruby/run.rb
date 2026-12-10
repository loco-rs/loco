# errors, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Owner < ActiveRecord::Base; end
class Post < ActiveRecord::Base; end

def sample
  e = Post.new.errors
  e.add(:title, :blank)
  e.add(:title, :too_long, count: 5)
  e.add(:title, :invalid)
  e.add(:title, "custom text")
  e.add(:base, "base message")
  e.add(:code, :taken)
  e
end

def details(e)
  e.details.transform_keys(&:to_s).transform_values { |v| v.map { |d| d.transform_keys(&:to_s).transform_values { |x| x.is_a?(Symbol) ? x.to_s : x } } }
end

def messages(e)
  e.map { |err| [err.attribute.to_s, err.message] }
end

STEPS = {}

STEPS["E01"] = lambda do
  e = sample
  { messages: messages(e), full_messages: e.full_messages, details: details(e), count: e.size }
end

STEPS["E02"] = lambda do
  e = sample
  {
    where_title: e.where(:title).size,
    where_title_blank: e.where(:title, :blank).size,
    of_kind_too_long: e.of_kind?(:title, :too_long),
    of_kind_taken_title: e.of_kind?(:title, :taken),
    added_too_long_5: e.added?(:title, :too_long, count: 5),
    added_too_long_6: e.added?(:title, :too_long, count: 6),
    added_custom: e.added?(:title, "custom text"),
    added_blank: e.added?(:title, :blank)
  }
end

STEPS["E03"] = lambda do
  e = sample
  blank = e.delete(:title, :blank) || []
  after_blank = messages(e)
  all_title = e.delete(:title) || []
  none = e.delete(:qty) || []
  { deleted_blank: blank, after_blank: after_blank, deleted_title: all_title, deleted_missing: none, left: messages(e) }
end

STEPS["E04"] = lambda do
  e = sample
  { title: e.full_messages_for(:title), code: e.full_messages_for(:code), qty: e.full_messages_for(:qty),
    on_title: e[:title] }
end

STEPS["E05"] = lambda do
  other = Post.new.errors
  other.add(:title, :blank)
  other.add(:code, "other text")
  e = Post.new.errors
  e.add(:qty, :invalid)
  e.import(other.objects.first, attribute: :tag)
  after_import = messages(e)
  e.merge!(other)
  { after_import: after_import, after_merge: messages(e), details: details(e) }
end

STEPS["E06"] = lambda do
  e = Post.new.errors
  {
    "blank" => e.generate_message(:title, :blank),
    "present" => e.generate_message(:title, :present),
    "accepted" => e.generate_message(:title, :accepted),
    "too_short" => e.generate_message(:title, :too_short, count: 3),
    "too_short_1" => e.generate_message(:title, :too_short, count: 1),
    "too_long" => e.generate_message(:title, :too_long, count: 3),
    "wrong_length" => e.generate_message(:title, :wrong_length, count: 3),
    "greater_than_or_equal_to" => e.generate_message(:title, :greater_than_or_equal_to, count: "2"),
    "less_than_or_equal_to" => e.generate_message(:title, :less_than_or_equal_to, count: "9"),
    "inclusion" => e.generate_message(:title, :inclusion),
    "exclusion" => e.generate_message(:title, :exclusion),
    "invalid" => e.generate_message(:title, :invalid),
    "taken" => e.generate_message(:title, :taken),
    "required" => e.generate_message(:title, :required),
    "not_a_number" => e.generate_message(:title, :not_a_number)
  }
end

STEPS["E07"] = lambda do
  e = Post.new.errors
  e.add(:title, :too_long, count: 4, message: "needs %{attribute} of at most %{count}")
  e.add(:code, :blank, message: "%{attribute} is required")
  { messages: messages(e), full_messages: e.full_messages, details: details(e) }
end

def klass_label(err)
  case err
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::ValueTooLong then "value_too_long"
  when ActiveModel::RangeError, ActiveRecord::RangeError then "value_out_of_range"
  else "#{err.class}"
  end
end

def attempt
  yield
  "ok"
rescue StandardError => e
  klass_label(e)
end

STEPS["E08"] = lambda do
  {
    not_null: attempt { Post.create!(title: nil, code: "n1", qty: 1, owner_id: 1, tag: "tag", small: 1) },
    unique: attempt { Post.create!(title: "t", code: "c1", owner_id: 1, tag: "tag") },
    foreign_key: attempt { Post.create!(title: "t", code: "c2", owner_id: 999, tag: "tag") },
    check: attempt { Post.create!(title: "t", code: "c3", qty: -1, owner_id: 1, tag: "tag") },
    too_long: attempt { Post.create!(title: "t", code: "c4", owner_id: 1, tag: "toolong") },
    out_of_range: attempt { Post.create!(title: "t", code: "c5", owner_id: 1, tag: "tag", small: 4_294_967_296) }
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
