# Findcreate, ActiveRecord side (D1893). `ruby run.rb <db> [FC01 ..]` prints one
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

class User < ActiveRecord::Base
end
class Tag < ActiveRecord::Base
  validates :name, presence: true, uniqueness: true
end
class Note < ActiveRecord::Base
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
def user(u) = [u.id, u.email, u.name, u.role, u.age, u.logins, u.persisted?, u.previously_new_record?, ts(u.created_at)]
def tag(t) = [t.id, t.name, t.kind, t.persisted?, t.previously_new_record?]
def errors(r) = r.errors.details.transform_values { |v| v.map { |e| e[:error].to_s } }

# The class of an exception and what it names.
def raised
  yield
rescue ActiveRecord::SoleRecordExceeded => e
  ["SoleRecordExceeded", e.record.respond_to?(:klass) ? e.record.klass.name : e.record.to_s]
rescue ActiveRecord::RecordNotFound => e
  ["RecordNotFound", e.model]
rescue ActiveRecord::RecordInvalid => e
  ["RecordInvalid", errors(e.record)]
rescue ActiveRecord::RecordNotUnique
  ["RecordNotUnique"]
end

def counts = [User.count, Tag.count, Note.count]

STEPS = {}

STEPS["FC01"] = lambda do
  found = logged { User.find_or_create_by(email: "ada@x.io") { |u| u.name = "Dup"; u.role = "x" } }
  made = logged { User.find_or_create_by(email: "new@x.io") { |u| u.name = "New"; u.role = "member" } }
  again = logged { User.find_or_create_by(email: "new@x.io") { |u| u.name = "Other"; u.role = "x" } }
  { found: [user(found[0]), found[1]], made: [user(made[0]), made[1]], again: [user(again[0]), again[1]], counts: counts }
end

STEPS["FC02"] = lambda do
  two = logged { User.find_or_create_by(name: "Bo", role: "member") }
  none = logged { User.find_or_create_by(name: "Zed", role: "guest") { |u| u.email = "zed@x.io" } }
  nil_found = logged { User.find_or_create_by(name: "Cy", age: nil) }
  nil_made = logged { User.find_or_create_by(name: "Nil", age: nil) { |u| u.email = "nil@x.io"; u.role = "guest" } }
  logins = logged { User.find_or_create_by(email: "lg@x.io", logins: 7) { |u| u.name = "Lg"; u.role = "member" } }
  { two: [user(two[0]), two[1]], none: [user(none[0]), none[1]], nil_found: [user(nil_found[0]), nil_found[1]],
    nil_made: [user(nil_made[0]), nil_made[1]], logins: [user(logins[0]), logins[1]], counts: counts }
end

STEPS["FC03"] = lambda do
  fine = logged { Tag.find_or_create_by!(name: "go") }
  existing = logged { Tag.find_or_create_by!(name: "rust") }
  blank_bang = logged { raised { Tag.find_or_create_by!(name: "") } }
  blank = logged { Tag.find_or_create_by(name: "") }
  with_kind = logged { Tag.find_or_create_by!(name: "zig") { |t| t.kind = "lang" } }
  { fine: [tag(fine[0]), fine[1]], existing: [tag(existing[0]), existing[1]], blank_bang: blank_bang,
    blank: [tag(blank[0]), errors(blank[0]), blank[1]], with_kind: [tag(with_kind[0]), with_kind[1]], counts: counts }
end

STEPS["FC04"] = lambda do
  fresh = logged { User.create_or_find_by(email: "fresh@x.io") { |u| u.name = "Fresh"; u.role = "member" } }
  existing = logged { User.create_or_find_by(email: "bo@x.io") { |u| u.name = "Dup"; u.role = "x" } }
  again = logged { User.create_or_find_by(email: "fresh@x.io") { |u| u.name = "Dup"; u.role = "x" } }
  { fresh: [user(fresh[0]), fresh[1]], existing: [user(existing[0]), existing[1]], again: [user(again[0]), again[1]], counts: counts }
end

STEPS["FC05"] = lambda do
  # The read back uses every attribute: a row that collides on email but differs on name is not found.
  mismatch = logged { raised { User.create_or_find_by(email: "ed@x.io", name: "Dup") { |u| u.role = "x" } } }
  match = logged { User.create_or_find_by(email: "ed@x.io", name: "Ed") { |u| u.role = "x" } }
  bang = logged { raised { User.create_or_find_by!(email: "ed@x.io", name: "Nope") { |u| u.role = "x" } } }
  { mismatch: mismatch, match: [user(match[0]), match[1]], bang: bang, counts: counts }
end

STEPS["FC06"] = lambda do
  # `Tag` validates uniqueness: the validation says no before the INSERT, `create` returns an invalid record
  # and `create_or_find_by` hands that back instead of reading the row.
  existing = logged { Tag.create_or_find_by(name: "rust") }
  existing_bang = logged { raised { Tag.create_or_find_by!(name: "ruby") } }
  fresh = logged { Tag.create_or_find_by(name: "elixir") }
  blank = logged { Tag.create_or_find_by(name: "") }
  { existing: [tag(existing[0]), errors(existing[0]), existing[1]], existing_bang: existing_bang,
    fresh: [tag(fresh[0]), fresh[1]], blank: [tag(blank[0]), errors(blank[0]), blank[1]], counts: counts }
end

STEPS["FC07"] = lambda do
  # The INSERT-first path inside a transaction: the failed INSERT rolls back to its savepoint and the
  # transaction stays usable.
  inside = logged do
    User.transaction do
      a = User.create_or_find_by(email: "cy@x.io") { |u| u.name = "Dup"; u.role = "x" }
      b = User.create!(email: "tx@x.io", name: "Tx", role: "member")
      c = User.create_or_find_by(email: "tx@x.io") { |u| u.name = "Dup"; u.role = "x" }
      [user(a), user(b), user(c)]
    end
  end
  rolled = logged do
    User.transaction do
      User.create_or_find_by(email: "rb@x.io") { |u| u.name = "Rb"; u.role = "member" }
      User.create_or_find_by(email: "di@x.io") { |u| u.name = "Dup"; u.role = "x" }
      raise ActiveRecord::Rollback
    end
  end
  { inside: inside, rolled: rolled[1], counts: counts, rb: User.exists?(email: "rb@x.io") }
end

STEPS["FC08"] = lambda do
  found = logged { User.find_or_initialize_by(email: "flo@x.io") { |u| u.name = "Dup" } }
  built = logged { User.find_or_initialize_by(email: "init@x.io") { |u| u.name = "Init"; u.role = "member" } }
  shape = [built[0].id, built[0].email, built[0].name, built[0].role, built[0].logins, built[0].new_record?]
  saved = logged { built[0].save }
  built_again = logged { User.find_or_initialize_by(email: "init@x.io") }
  { found: [user(found[0]), found[1]], built: [shape, built[1]],
    saved: [saved[0], saved[1], built[0].id, ts(built[0].created_at)], built_again: [user(built_again[0]), built_again[1]], counts: counts }
end

STEPS["FC09"] = lambda do
  admin = logged { User.where(role: "admin").first_or_create(email: "unused@x.io", name: "Unused") }
  boss = logged { User.where(role: "boss").first_or_create(email: "boss@x.io", name: "Boss") }
  boss_again = logged { User.where(role: "boss").first_or_create(email: "other@x.io", name: "Other") }
  oldest = logged { User.order(age: :desc).first_or_create(email: "unused2@x.io", name: "Unused", role: "x") }
  init = logged { User.where(role: "ghost").first_or_initialize(email: "ghost@x.io", name: "Ghost") }
  { admin: [user(admin[0]), admin[1]], boss: [user(boss[0]), boss[1]], boss_again: [user(boss_again[0]), boss_again[1]],
    oldest: [user(oldest[0]), oldest[1]], init: [user(init[0]), init[1]], counts: counts }
end

STEPS["FC10"] = lambda do
  # Only equality conditions fill the new record: a range, an array, SQL text and `not` do not.
  range = logged { User.where(age: 20..30).first_or_initialize(email: "r@x.io", name: "R", role: "m") }
  array = logged { User.where(role: %w[a b]).first_or_initialize(email: "a@x.io", name: "A") }
  sql = logged { User.where("age > 90").first_or_initialize(email: "s@x.io", name: "S", role: "m") }
  negated = logged { User.where.not(role: "member").where(age: nil).first_or_initialize(email: "n@x.io", name: "N", role: "m") }
  two = logged { User.where(role: "vip", age: 99).first_or_create(email: "vip@x.io", name: "Vip") }
  shape = ->(u) { [u.id, u.email, u.name, u.role, u.age, u.persisted?] }
  { range: [shape.(range[0]), range[1]], array: [shape.(array[0]), array[1]], sql: [shape.(sql[0]), sql[1]],
    negated: [shape.(negated[0]), negated[1]], two: [shape.(two[0]), two[1]], counts: counts }
end

STEPS["FC11"] = lambda do
  checks = {
    any: -> { User.exists? }, id: -> { User.exists?(1) }, missing_id: -> { User.exists?(99) },
    attrs: -> { User.exists?(email: "ada@x.io") },
    attrs_miss: -> { User.exists?(email: "nobody@x.io") }, sql: -> { User.exists?(["age > ?", 40]) },
    zero: -> { User.exists?(0) },
    scope: -> { User.where(role: "member").exists? }, scope_arg: -> { User.where(role: "member").exists?(age: 28) },
    scope_miss: -> { User.where(role: "member").exists?(role: "admin") }, none: -> { User.none.exists? },
    limit0: -> { User.limit(0).exists? }, tags: -> { Tag.exists?(name: "sql") }, notes: -> { Note.where(body: "beta").exists? }
  }
  checks.to_h { |k, f| r = logged(&f); [k, r] }
end

SCOPES = {
  all: -> { User.all }, member: -> { User.where(role: "member") }, admin: -> { User.where(role: "admin") },
  guest: -> { User.where(role: "guest") }, ghost: -> { User.where(role: "ghost") }
}.freeze

STEPS["FC12"] = lambda do
  SCOPES.to_h do |name, scope|
    [name, { any: logged { scope.().any? }, none: logged { scope.().none? }, one: logged { scope.().one? },
             many: logged { scope.().many? }, empty: logged { scope.().empty? } }]
  end
end

STEPS["FC13"] = lambda do
  { limit1_many: logged { User.limit(1).many? }, limit2_many: logged { User.limit(2).many? },
    offset5_one: logged { User.offset(5).one? }, offset5_many: logged { User.offset(5).many? },
    offset6_none: logged { User.offset(6).none? }, offset6_any: logged { User.offset(6).any? },
    limit0_any: logged { User.limit(0).any? }, limit0_none: logged { User.limit(0).none? },
    ordered_many: logged { User.order(:age).many? }, ordered_one: logged { User.where(role: "guest").order(:age).one? },
    distinct_roles_many: logged { User.select(:role).distinct.many? }, distinct_guest_one: logged { User.where(role: "guest").select(:role).distinct.one? },
    notes_beta_many: logged { Note.where(body: "beta").many? }, notes_kind_one: logged { Note.where(kind: "c", body: "epsilon").one? },
    none_rel: logged { User.none.many? }, none_any: logged { User.none.any? }, none_none: logged { User.none.none? } }
end

STEPS["FC14"] = lambda do
  members = -> { User.where(role: "member") }
  loaded = nil
  load = logged { loaded = members.().load; loaded.size }
  { load: load,
    predicates: logged { [loaded.any?, loaded.none?, loaded.one?, loaded.many?, loaded.empty?, loaded.size, loaded.loaded?] },
    exists: logged { loaded.exists? },
    count: logged { loaded.count },
    block_any: logged { members.().any? { |u| u.age == 28 } },
    block_none: logged { members.().none? { |u| u.age == 28 } },
    block_one: logged { members.().one? { |u| u.age.nil? } },
    block_many: logged { members.().many? { |u| u.age == 28 } },
    unloaded_after: logged { [User.where(role: "guest").any?, User.where(role: "guest").none?] } }
end

STEPS["FC15"] = lambda do
  { guest: logged { raised { User.where(role: "guest").sole.name } },
    ghost: logged { raised { User.where(role: "ghost").sole } },
    members: logged { raised { User.where(role: "member").sole } },
    sole_email: logged { raised { User.find_sole_by(email: "ada@x.io").name } },
    sole_admin: logged { raised { User.find_sole_by(role: "admin") } },
    sole_two: logged { raised { User.find_sole_by(role: "member", age: 28) } },
    sole_none: logged { raised { User.find_sole_by(email: "nobody@x.io") } },
    note_beta: logged { raised { Note.where(body: "beta").sole } },
    note_pair: logged { raised { Note.find_sole_by(kind: "a", body: "beta").id } },
    note_all: logged { raised { Note.sole } },
    tag_sql: logged { raised { Tag.where(kind: nil).sole.name } },
    nil_attr: logged { raised { User.find_sole_by(age: nil).name } },
    ordered: logged { raised { User.where(role: "guest").order(:name).sole.name } } }
end

STEPS["FC16"] = lambda do
  # A second round of the race path after other writes: counts, stamps and the unique index agree.
  User.where(role: "member").update_all(logins: 1)
  again = logged { User.create_or_find_by(email: "ada@x.io") { |u| u.name = "Dup"; u.role = "x" } }
  made = logged { User.create_or_find_by(email: "last@x.io") { |u| u.name = "Last"; u.role = "guest"; u.age = 1 } }
  find = logged { User.find_or_create_by(email: "last@x.io") }
  sole = logged { raised { User.find_sole_by(email: "last@x.io").name } }
  { again: [user(again[0]), again[1]], made: [user(made[0]), made[1]], find: [user(find[0]), find[1]], sole: sole,
    roles: User.group(:role).order(:role).count.to_a, counts: counts }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
