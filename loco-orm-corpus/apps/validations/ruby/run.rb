# Validations, ActiveRecord side (XF, D1850). `ruby run.rb <sqlite-path|pg-url> [VL01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class User < ActiveRecord::Base
  validates :email, presence: true, format: { with: /\A[^@\s]+@[^@\s]+\z/ }, uniqueness: true
  validates :handle, presence: true, length: { minimum: 3, maximum: 12 }, uniqueness: { scope: :org_id }
  validate :handle_not_reserved
  validates :nick, uniqueness: { case_sensitive: false }
  validates :code, uniqueness: true
  validates :slug, uniqueness: { conditions: -> { where(status: "active") } }
  validates :age, numericality: { greater_than: 17, less_than: 120 }, allow_nil: true
  validates :kind, inclusion: { in: %w[admin guest user] }
  validates :role, exclusion: { in: %w[root] }
  validates :bio, length: { maximum: 20 }
  validates :password, presence: true, on: :create
  validates :note, presence: true, on: :update
  validates :source, presence: true, on: :import

  def handle_not_reserved
    errors.add(:handle, "is reserved") if %w[admin root].include?(handle)
  end
end

class Org < ActiveRecord::Base; end
class Member < ActiveRecord::Base
  belongs_to :org, optional: false
end
class Team < ActiveRecord::Base
  has_many :players
  validates :players, presence: true
end
class Player < ActiveRecord::Base
  belongs_to :team
end

# attribute and type of every error, in the order they were added (string messages are custom errors)
def errs(r)
  { ok: false, details: r.errors.map { |e| [e.attribute.to_s, e.type.is_a?(Symbol) ? e.type.to_s : "custom"] },
    full: r.errors.full_messages }
end

def outcome_of(r, ok)
  ok ? { ok: true } : errs(r)
end

U = Struct.new(:attrs) do
  def self.n(n)
    new({ email: "u#{n}@example.com", org_id: 1, handle: "user#{n}", nick: "Nick#{n}", code: "C#{n}", slug: nil, age: nil,
          kind: "user", role: "member", bio: nil, password: "secret", note: nil, source: nil, status: "active" })
  end

  def with(**kw) = U.new(attrs.merge(kw))
  def build = User.new(attrs)
  def create = build.then { |u| [u, u.save] }
  def valid(ctx = nil) = build.then { |u| [u, ctx ? u.valid?(ctx) : u.valid?] }
end

def res(pair) = outcome_of(pair[0], pair[1])
def users = User.count

STEPS = {}

STEPS["VL01"] = lambda do
  valid = res(U.n(10).valid)
  before = users
  created = res(U.n(10).create)
  { valid: valid, before: before, created: created, after: users }
end

STEPS["VL02"] = lambda do
  { email_blank: res(U.n(11).with(email: "").create), handle_blank: res(U.n(11).with(handle: "  ").create),
    both: res(U.n(11).with(email: " ", handle: "").create) }
end

STEPS["VL03"] = lambda do
  { short: res(U.n(12).with(handle: "ab").create), long: res(U.n(12).with(handle: "abcdefghijklm").create),
    exact_min: res(U.n(12).with(handle: "abc").valid), bio: res(U.n(12).with(bio: "x" * 21).create),
    bio_ok: res(U.n(12).with(bio: "x" * 20).valid) }
end

STEPS["VL04"] = lambda do
  ["plain", "a@b", "@b.c", "a b@c.d", "a@b@c.d"].map { |e| [e, res(U.n(13).with(email: e).valid)] }
end

STEPS["VL05"] = lambda do
  dup = res(U.n(14).with(email: "ann@example.com").create)
  ann = User.find(1)
  ann.email = "ann@example.com"
  { dup: dup, self: outcome_of(ann, ann.save) }
end

STEPS["VL06"] = lambda do
  { same_org: res(U.n(15).with(handle: "ann").create), other_org: res(U.n(16).with(handle: "ann", org_id: 2).create) }
end

STEPS["VL07"] = lambda do
  { nick_other_case: res(U.n(17).with(nick: "ANNIE").create), nick_same: res(U.n(17).with(nick: "annie").valid),
    email_other_case: res(U.n(18).with(email: "ANN@example.com").valid) }
end

STEPS["VL08"] = lambda do
  { nil_when_nil_exists: res(U.n(19).with(code: nil).valid), set_value: res(U.n(20).with(code: "Z9").valid),
    taken_value: res(U.n(21).with(code: "A1").valid) }
end

STEPS["VL09"] = lambda do
  { vs_active: res(U.n(22).with(slug: "beta").valid),
    vs_archived_only: res(U.n(23).with(slug: "alpha", status: "archived").valid),
    alpha_active: res(U.n(24).with(slug: "alpha").valid) }
end

STEPS["VL10"] = lambda do
  [nil, 17, 18, 119, 120, 0].map { |age| [age, res(U.n(25).with(age: age).valid)] }
end

STEPS["VL11"] = lambda do
  { kind_bad: res(U.n(26).with(kind: "boss").valid), kind_ok: res(U.n(26).with(kind: "guest").valid),
    role_root: res(U.n(26).with(role: "root").valid) }
end

STEPS["VL12"] = lambda do
  { admin: res(U.n(27).with(handle: "admin").valid), root: res(U.n(27).with(handle: "root").valid),
    fine: res(U.n(27).with(handle: "rooty").valid) }
end

STEPS["VL13"] = lambda do
  no_password = res(U.n(28).with(password: nil).valid)
  ann = User.find(1)
  ann.bio = "hi"
  update_no_note = outcome_of(ann, ann.save)
  ann = User.find(1)
  ann.note = "n"
  update_note = outcome_of(ann, ann.save)
  { create_no_password: no_password, update_no_note: update_no_note, update_with_note: update_note,
    import_missing: res(U.n(29).valid(:import)), import_ok: res(U.n(29).with(source: "csv").valid(:import)) }
end

STEPS["VL14"] = lambda do
  t = Team.new(name: "empty")
  m = ->(org_id) { Member.new(name: "m", org_id: org_id).then { |r| outcome_of(r, r.save) } }
  { no_org: m.call(nil), missing_org: m.call(999), ok: m.call(1), team_without_players: outcome_of(t, t.valid?) }
end

STEPS["VL15"] = lambda do
  before = users
  u = User.new(U.n(30).with(email: "bad", handle: "a", kind: "x", role: "root", bio: "y" * 30).attrs)
  many = outcome_of(u, u.valid?)
  { many: many, rows_unchanged: users == before }
end

STEPS["VL16"] = lambda do
  { users: users, members: Member.count }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
