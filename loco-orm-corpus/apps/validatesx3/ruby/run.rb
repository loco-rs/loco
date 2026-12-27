# Validatesx3, ActiveRecord side (D2805). `ruby run.rb <db> [V01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

# `validates_with`: a validator class with options.
class RoleGuard < ActiveModel::Validator
  def validate(record)
    return unless record.role == options[:forbidden]
    record.errors.add(:role, :exclusion)
    record.errors.add(:base, "the #{options[:forbidden]} role is reserved")
  end
end

class Team < ActiveRecord::Base
  validates :name, presence: true
  has_many :members
  validates_associated :members
end

class Member < ActiveRecord::Base
  belongs_to :team, optional: true
  validates :name, length: { minimum: 3 }, allow_nil: true
  validates :nick, length: { minimum: 3 }, allow_blank: true
  validates :email, format: { with: /\A\S+@\S+\z/ }, allow_blank: true
  validates :age, numericality: { greater_than: 0 }, allow_nil: true
  validates :role, inclusion: { in: %w[admin user] }, allow_nil: true
  validates_with RoleGuard, forbidden: "root"
  validate :ctx_rule, on: :ctx
  validate :other_rule, on: [:other, :ctx]

  def ctx_rule
    errors.add(:name, "must be set in ctx") if name.nil?
  end

  def other_rule
    errors.add(:base, "other-or-ctx")
  end
end

# Strict: the failure raises.
class Strict < ActiveRecord::Base
  self.table_name = "members"
  validates :name, presence: true, strict: true
  validates :bio, length: { maximum: 5 }, strict: true
end

# allow_blank with uniqueness, a condition, and a message.
class Unique < ActiveRecord::Base
  self.table_name = "members"
  validates :email, uniqueness: true, allow_blank: true
  validates :bio, length: { minimum: 3, message: "needs %{count}+" }, allow_blank: true, if: :named?
  validates :role, exclusion: { in: %w[root] }, allow_nil: true, unless: :nameless?

  def named? = !name.nil?
  def nameless? = name.nil?
end

def show(rec, ctx = nil)
  ok = ctx ? rec.valid?(ctx) : rec.valid?
  { ok: ok, details: rec.errors.map { |e| [e.attribute.to_s, e.type.to_s] }, full: rec.errors.full_messages }
end
def m(**a) = Member.new(**a)

STEPS = {}

# V01 allow_nil: nil passes, "" and " " are checked.
STEPS["V01"] = lambda do
  { nil: show(m(name: nil)), empty: show(m(name: "")), blank: show(m(name: " ")), short: show(m(name: "ab")), ok: show(m(name: "abc")),
    role_nil: show(m(role: nil)), role_empty: show(m(role: "")), age_nil: show(m(age: nil)), age_zero: show(m(age: 0)) }
end

# V02 allow_blank: nil, "" and " " pass; a short value fails.
STEPS["V02"] = lambda do
  { nil: show(m(nick: nil)), empty: show(m(nick: "")), blank: show(m(nick: "  ")), short: show(m(nick: "ab")), ok: show(m(nick: "abc")),
    email_nil: show(m(email: nil)), email_empty: show(m(email: "")), email_blank: show(m(email: " ")), email_bad: show(m(email: "nope")), email_ok: show(m(email: "a@b.c")) }
end

# V03 validates_with: a validator class and its options.
STEPS["V03"] = lambda do
  { root: show(m(role: "root")), admin: show(m(role: "admin")), nil: show(m(role: nil)), both: show(m(role: "root", name: "ab")) }
end

# V04 custom contexts: valid?(:ctx) runs the context's methods, plus those without on:.
STEPS["V04"] = lambda do
  { none: show(m), ctx: show(m, :ctx), other: show(m, :other), named: show(m(name: "abc"), :ctx), create: show(m, :create), array: show(m, [:ctx, :other]), update: show(Member.find(1), :update) }
end

# V05 errors.add with a symbol, options, a proc message, base; added? and of_kind?.
STEPS["V05"] = lambda do
  r = m
  r.errors.add(:name, :too_short, count: 3)
  r.errors.add(:name, :blank)
  r.errors.add(:nick, :invalid, message: "is odd")
  r.errors.add(:base, "whole thing")
  r.errors.add(:age, "plain text")
  { full: r.errors.full_messages, details: r.errors.map { |e| [e.attribute.to_s, e.type.to_s] }, added: [r.errors.added?(:name, :blank), r.errors.added?(:name, :too_short, count: 3), r.errors.added?(:name, :too_short, count: 4)],
    of_kind: [r.errors.of_kind?(:name, :blank), r.errors.of_kind?(:nick, :invalid), r.errors.of_kind?(:age, "plain text")], messages: r.errors.messages.transform_values(&:dup).sort.to_h }
end

# V06 strict: true raises ActiveModel::StrictValidationFailed.
STEPS["V06"] = lambda do
  try = lambda do |rec|
    rec.valid?
    { raised: nil }
  rescue => e
    { raised: e.class.name.split("::").last, message: e.message }
  end
  { name_blank: try.(Strict.new(name: nil)), name_ok: try.(Strict.new(name: "x")), bio_long: try.(Strict.new(name: "x", bio: "toolong")), bio_ok: try.(Strict.new(name: "x", bio: "ok")),
    both: try.(Strict.new(name: nil, bio: "toolong")), save: (Strict.create(name: nil) rescue [$!.class.name.split("::").last, $!.message]), create_bang: (Strict.create!(name: nil) rescue [$!.class.name.split("::").last, $!.message]), rows: Strict.count }
end

# V07 validates_associated: the owner is invalid when a built or loaded member is.
STEPS["V07"] = lambda do
  t = Team.new(name: "green")
  t.members.build(name: "ab")
  a = show(t)
  t2 = Team.new(name: "green")
  t2.members.build(name: "abc")
  t3 = Team.new(name: "")
  t3.members.build(name: "ab")
  { bad_child: a, ok: show(t2), both: show(t3), loaded: show(Team.find(1)), child_errors: t.members.first.errors.full_messages }
end

# V08 errors.delete, clear, merge, and a second valid? that recomputes.
STEPS["V08"] = lambda do
  r = m(name: "ab", role: "x", age: -1)
  r.valid?
  before = r.errors.full_messages
  deleted = r.errors.delete(:role)
  after = r.errors.full_messages
  r.name = "abc"
  again = show(r)
  other = m(nick: "ab")
  other.valid?
  r.errors.merge!(other.errors)
  merged = r.errors.full_messages
  r.errors.clear
  { before: before, deleted: deleted, after: after, again: again, merged: merged, cleared: [r.errors.empty?, r.errors.size] }
end

# V09 validation callbacks view: `valid?` clears earlier errors; a save with errors leaves the row; update with invalid values.
STEPS["V09"] = lambda do
  r = Member.find(1)
  r.name = "x"
  first = show(r)
  saved = r.save
  r.name = "xyz"
  second = show(r)
  { first: first, saved: saved, second: second, stored: Member.find(1).name, update_false: Member.find(2).update(age: -5), update_ok: Member.find(2).update(age: 6) }
end

# V10 uniqueness with allow_blank: a blank email is never a duplicate; a real one is.
STEPS["V10"] = lambda do
  { dup: show(Unique.new(email: "a@x.io")), nil: show(Unique.new(email: nil)), empty: show(Unique.new(email: "")), blank: show(Unique.new(email: " ")), fresh: show(Unique.new(email: "z@x.io")),
    self: show(Unique.find(1)) }
end

# V11 allow_blank with a condition and a message; allow_nil with unless.
STEPS["V11"] = lambda do
  { named_short: show(Unique.new(name: "n", bio: "ab")), named_blank: show(Unique.new(name: "n", bio: " ")), unnamed_short: show(Unique.new(bio: "ab")),
    role_root_named: show(Unique.new(name: "n", role: "root")), role_root_unnamed: show(Unique.new(role: "root")), role_nil: show(Unique.new(name: "n", role: nil)) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
