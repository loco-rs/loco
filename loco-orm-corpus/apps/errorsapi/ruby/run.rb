# Errorsapi corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

EMAIL_SHAPE = /\A[^@\s]+@[^@\s]+\z/

class Member < ActiveRecord::Base
  self.table_name = "members"
  validates :name, presence: true, length: { minimum: 3, maximum: 8 }
  validates :email, format: { with: EMAIL_SHAPE }
  validates :age, numericality: { greater_than: 17, less_than: 120 }, allow_nil: true
  validates :role, inclusion: { in: %w[admin user] }
  validates :handle, exclusion: { in: %w[root] }
  validate { errors.add(:base, "Spam is not welcome") if name == "spam" }
end

class Custom < ActiveRecord::Base
  self.table_name = "members"
  validates :name, presence: { message: "Give a name" }, length: { minimum: 3, message: "needs %{count} chars, not %{value}" }
  validates :role, inclusion: { in: %w[admin user], message: "%{value} is not a role" }
  validates :handle, format: { with: EMAIL_SHAPE, message: "%{attribute} is not an address" }
end

def good
  Member.new(name: "carol", email: "carol@example.com", age: 30, role: "user", handle: "carrie")
end

def all_bad
  Member.new(name: "ab", email: "nope", age: 5, role: "boss", handle: "root")
end

def norm_details(rec)
  rec.errors.details.transform_values { |v| v.map { |d| d.transform_keys(&:to_s).transform_values { |x| x.is_a?(Symbol) ? x.to_s : x } } }
end

def details(rec)
  ok = rec.valid?
  { valid: ok, details: ok ? {} : norm_details(rec) }
end

def reset_i18n
  I18n.backend = I18n::Backend::Simple.new
end

STEPS = {}

STEPS["E01"] = lambda do
  m = ->(attrs) { good.tap { |g| attrs.each { |k, v| g[k] = v } } }
  { valid: details(good), blank_name: details(m.(name: "")), short_name: details(m.(name: "ab")),
    long_name: details(m.(name: "abcdefghi")), bad_email: details(m.(email: "nope")),
    young: details(m.(age: 5)), old: details(m.(age: 200)), no_age: details(m.(age: nil)),
    bad_role: details(m.(role: "boss")), reserved: details(m.(handle: "root")), all_bad: details(all_bad) }
end

STEPS["E02"] = lambda do
  r = all_bad
  r.valid?
  { messages: r.errors.messages, full_messages: r.errors.full_messages, count: r.errors.count,
    attributes: r.errors.map { |e| e.attribute.to_s } }
end

STEPS["E03"] = lambda do
  reset_i18n
  I18n.backend.store_translations(:en, activerecord: { attributes: { member: { name: "Full name", email: "E-mail address", age: "Years" } } })
  r = all_bad
  r.valid?
  { messages: r.errors.messages, full_messages: r.errors.full_messages }
ensure
  reset_i18n
end

STEPS["E04"] = lambda do
  reset_i18n
  I18n.backend.store_translations(:en, activerecord: {
    errors: { messages: {
      too_short: "needs %{count}+ characters, got '%{value}' (%{attribute})",
      inclusion: "%{value} is not a %{attribute}",
      invalid: "'%{value}' looks wrong",
      greater_than: "%{attribute} must top %{count}, not %{value}",
      exclusion: "%{value} is taken by the system" } },
    attributes: { member: { name: "Name given" } } })
  r = all_bad
  r.valid?
  { messages: r.errors.messages, full_messages: r.errors.full_messages }
ensure
  reset_i18n
end

STEPS["E05"] = lambda do
  bad = Custom.new(name: "ab", role: "boss", handle: "x")
  bad.valid?
  ok = Custom.new(name: "carol", role: "user", handle: "xyz")
  { details: norm_details(bad), messages: bad.errors.messages, full_messages: bad.errors.full_messages, valid: ok.valid? }
end

STEPS["E06"] = lambda do
  e = all_bad.tap(&:valid?).errors
  { of_kind_too_short: e.of_kind?(:name, :too_short), of_kind_blank: e.of_kind?(:name, :blank),
    of_kind_invalid: e.of_kind?(:email, :invalid),
    added_with_count: e.added?(:name, :too_short, count: 3), added_wrong_count: e.added?(:name, :too_short, count: 4),
    added_message: e.added?(:email, "is invalid"),
    where_name: e.where(:name).map { |x| x.type.to_s }, where_role: e.where(:role).map { |x| x.type.to_s },
    where_age: e.where(:age).map { |x| x.type.to_s } }
end

STEPS["E07"] = lambda do
  spam = good.tap { |g| g.name = "spam" }
  spam.valid?
  both = good.tap { |g| g.name = "spam"; g.age = 5 }
  both.valid?
  { details: norm_details(spam), messages: spam.errors.messages, full_messages: spam.errors.full_messages,
    both_full: both.errors.full_messages, both_details: norm_details(both) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
