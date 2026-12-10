# Attrassign, ActiveRecord side (D1915). `ruby run.rb <db> [FC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class Account < ActiveRecord::Base
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

# The verbs of the statements a block sends, in order: [value, verbs].
VERBS = %w[SELECT INSERT UPDATE DELETE].freeze
def logged
  verbs = []
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    next if payload[:name] == "SCHEMA" || payload[:cached]
    verb = payload[:sql].lstrip.split(/\s+/, 2).first.upcase
    verbs << verb if VERBS.include?(verb)
  end
  value = yield
  [value, verbs]
ensure
  ActiveSupport::Notifications.unsubscribe(sub)
end

# A user as the step prints it: id, email, name, role, age, logins, persisted, created, stamp.

def acct(a) = [a.id, a.name, a.email, a.nickname, a.bio, a.age, a.active, a.score, ts(a.updated_at)]
def changes_of(a) = a.changes.transform_values { |v| v.map { |x| x.respond_to?(:utc) ? ts(x) : x } }
def attrs_of(a) = a.attributes.except("created_at", "updated_at")

# The class of an exception and its message.
def raised
  yield
rescue ActiveModel::MissingAttributeError => e
  ["MissingAttributeError", e.message]
rescue ActiveRecord::NotNullViolation
  ["NotNullViolation"]
end

STEPS = {}

STEPS["AA01"] = lambda do
  a = Account.new
  a.assign_attributes(name: "New", age: 30, email: "new@x.io")
  before = [a.id, a.name, a.age, a.active, a.score, a.new_record?, a.changed?]
  saved = logged { a.save }
  { before: before, saved: saved, after: acct(a), count: Account.count }
end

STEPS["AA02"] = lambda do
  a = Account.find(1)
  a.assign_attributes(name: "Ada L", age: 37, bio: nil)
  pending = { changed: a.changed?, names: a.changed.sort, changes: changes_of(a), name_was: a.name_was, age_change: a.age_change,
              in_db: a.attribute_in_database(:name), now: [a.name, a.age, a.bio] }
  stored = Account.find(1).then { |r| [r.name, r.age, r.bio] }
  saved = logged { a.save }
  { pending: pending, stored: stored, saved: saved, saved_changes: a.saved_changes.keys.sort, changed_after: a.changed?, row: acct(a) }
end

STEPS["AA03"] = lambda do
  a = Account.find(2)
  a.assign_attributes(name: "Bo", age: 28, bio: "")
  noop = { changed: a.changed?, changes: changes_of(a), save: logged { a.save }, row: acct(a) }
  a.assign_attributes(nickname: "bo")
  a.assign_attributes(nickname: nil)
  back = { changed: a.changed?, save: logged { a.save } }
  { noop: noop, back: back }
end

STEPS["AA04"] = lambda do
  a = Account.find(3)
  a[:age] = 41
  a.write_attribute(:bio, "hello")
  reads = [a[:age], a.read_attribute(:bio), a["name"], a.read_attribute(:score), a[:id]]
  pending = { changed: a.changed.sort, changes: changes_of(a) }
  saved = logged { a.save }
  { reads: reads, pending: pending, saved: saved, row: acct(a), second: logged { a.save } }
end

STEPS["AA05"] = lambda do
  a = Account.find(4)
  updated = logged { a.update(name: "Dee", score: 10) }
  bang = logged { a.update!(score: 10) }
  klass = logged { Account.update(5, { nickname: "e" }) }
  klass_row = Account.find(5).then { |r| acct(r) }
  { updated: updated, row: acct(a), bang: bang, klass: [klass[0].class.name, klass[1]], klass_row: klass_row }
end

STEPS["AA06"] = lambda do
  full = Account.find(1)
  partial = Account.select(:id, :name).order(:id).first
  { class: %w[name id created_at zzz email].map { |n| Account.has_attribute?(n) }, symbol: [Account.has_attribute?(:age), Account.has_attribute?(:zzz)],
    full: [full.has_attribute?(:age), full.has_attribute?("name"), full.has_attribute?(:zzz)],
    partial: [partial.has_attribute?(:name), partial.has_attribute?(:age), partial.has_attribute?("id")],
    names: Account.attribute_names, partial_names: partial.attribute_names }
end

STEPS["AA07"] = lambda do
  Account.order(:id).map do |a|
    [a.name, %i[email nickname bio age score active].map { |c| a.attribute_present?(c) }, %i[email nickname bio age score active].map { |c| a.public_send(:"#{c}?") }]
  end
end

STEPS["AA08"] = lambda do
  { first: attrs_of(Account.find(1)), keys: Account.find(3).attributes.keys, nulls: attrs_of(Account.find(3)).select { |_, v| v.nil? }.keys,
    new: attrs_of(Account.new), size: Account.find(2).attributes.size, ts_keys: Account.find(1).attributes.keys.last(2) }
end

STEPS["AA09"] = lambda do
  { id_name: Account.select(:id, :name).order(:id).map { |a| attrs_of(a) }.first(2),
    reversed: Account.select(:name, :id).order(:id).first.attributes.keys,
    age: Account.select(:id, :age).where.not(age: nil).order(:id).map { |a| attrs_of(a) },
    one: Account.select(:name).order(:id).first.attributes,
    all_cols: Account.select(:id, :name, :email, :nickname, :bio, :age, :active, :score).first.attribute_names,
    star: Account.select("accounts.*").first.attribute_names }
end

STEPS["AA10"] = lambda do
  p = Account.select(:id, :name).order(:id).first
  { dot: raised { p.age }, brackets: raised { p[:age] }, read: raised { p.read_attribute(:age) }, string: raised { p["bio"] },
    present: raised { p.attribute_present?(:age) }, predicate: raised { p.bio? }, name_ok: p.name, id_ok: p.id,
    has: [p.has_attribute?(:age), p.has_attribute?(:name)] }
end

STEPS["AA11"] = lambda do
  p = Account.select(:id, :name).order(:id).first
  p[:age] = 5
  after_write = [p[:age], p.has_attribute?(:age), p.attribute_names, p.changed.sort]
  p.name = "Adam"
  { after_write: after_write, name: p.name, still_missing: raised { p.email } }
end

STEPS["AA12"] = lambda do
  new = Account.new(name: "Ctor", age: 3)
  built = Account.new
  { ctor: [new.name, new.age, new.active, new.score, new.new_record?], defaults: [built.name, built.email, built.active, built.score, built.age, built.id],
    create: logged { Account.create(name: "Made", nickname: "m") }.then { |a, v| [acct(a), v] },
    create_default: Account.create(name: "Dflt").then { |a| [a.active, a.score] }, attributes_eq: Account.new(name: "x").attributes.keys == Account.column_names }
end

STEPS["AA13"] = lambda do
  a = Account.find(6)
  a.assign_attributes(score: 4, nickname: "flo")
  saved = logged { a.save }
  { changes: a.saved_changes.transform_values { |v| v }, saved_to: [a.saved_change_to_score?, a.saved_change_to_age?, a.score_before_last_save, a.saved_change_to_nickname],
    changed: a.changed?, previous: a.previous_changes.keys.sort, saved: saved }
end

STEPS["AA14"] = lambda do
  a = Account.find(1)
  a.assign_attributes(name: "X", age: 1)
  a.assign_attributes(name: "Ada", age: 36)
  reverted = { changed: a.changed?, changes: changes_of(a) }
  a.assign_attributes(name: "Y")
  a.restore_attributes
  { reverted: reverted, restored: [a.name, a.changed?], row: acct(Account.find(1)) }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
