# Uniqueness corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class ByEmail < ActiveRecord::Base
  self.table_name = "people"
  validates :email, uniqueness: true
end

class ByHandle < ActiveRecord::Base
  self.table_name = "people"
  validates :handle, uniqueness: { scope: :org }
end

class ByNick < ActiveRecord::Base
  self.table_name = "people"
  validates :nick, uniqueness: { case_sensitive: false }
end

class ByCode < ActiveRecord::Base
  self.table_name = "people"
  validates :code, uniqueness: true, allow_nil: true
end

class ByActive < ActiveRecord::Base
  self.table_name = "people"
  validates :handle, uniqueness: { conditions: -> { where(active: true) } }
end

class OnCreate < ActiveRecord::Base
  self.table_name = "people"
  validates :email, uniqueness: true, on: :create
end

class Raced < ActiveRecord::Base
  self.table_name = "people"
end

def attrs(extra = {})
  { email: "new@example.com", org: 9, handle: "new", nick: "New", code: nil }.merge(extra)
end

# `[valid?, errors.details, errors.messages]`
def check(rec)
  ok = rec.valid?
  { valid: ok, details: rec.errors.details.transform_values { |v| v.map { |d| d.transform_keys(&:to_s).transform_values { |x| x.is_a?(Symbol) ? x.to_s : x } } },
    messages: rec.errors.messages }
end

STEPS = {}

STEPS["U01"] = lambda do
  { duplicate: check(ByEmail.new(attrs(email: "ann@example.com"))), fresh: check(ByEmail.new(attrs)),
    self_update: check(ByEmail.find(1)), changed_to_taken: check(ByEmail.find(2).tap { |p| p.email = "ann@example.com" }),
    case_differs: check(ByEmail.new(attrs(email: "ANN@example.com"))) }
end

STEPS["U02"] = lambda do
  { same_org: check(ByHandle.new(attrs(handle: "ann", org: 1))), other_org: check(ByHandle.new(attrs(handle: "ann", org: 3))),
    taken_elsewhere: check(ByHandle.new(attrs(handle: "bob", org: 2))), existing: check(ByHandle.find(3)) }
end

STEPS["U03"] = lambda do
  { same_case: check(ByNick.new(attrs(nick: "Annie"))), other_case: check(ByNick.new(attrs(nick: "annie"))),
    upper: check(ByNick.new(attrs(nick: "ANNIE"))), fresh: check(ByNick.new(attrs(nick: "Zed"))),
    unicode: check(ByNick.new(attrs(nick: "annIE"))) }
end

STEPS["U04"] = lambda do
  { taken: check(ByCode.new(attrs(code: "c1"))), nil_code: check(ByCode.new(attrs(code: nil))),
    two_nils: check(ByCode.new(attrs(code: nil, email: "x@example.com"))), fresh: check(ByCode.new(attrs(code: "c9"))) }
end

STEPS["U05"] = lambda do
  { among_active: check(ByActive.new(attrs(handle: "ann"))), only_inactive: check(ByActive.new(attrs(handle: "bob"))),
    inactive_dup: check(ByActive.find(3).tap { |p| p.handle = "ann" }) }
end

STEPS["U06"] = lambda do
  create_dup = OnCreate.new(attrs(email: "ann@example.com"))
  existing = OnCreate.find(2)
  existing.email = "ann@example.com"
  { on_create_new: check(create_dup), on_create_update: check(existing) }
end

STEPS["U07"] = lambda do
  # The validation passes (another model without the rule), the unique index refuses: the race.
  first = Raced.create!(attrs(email: "r1@example.com", race_key: "k1"))
  err = begin
    Raced.create!(attrs(email: "r2@example.com", race_key: "k1"))
    nil
  rescue ActiveRecord::RecordNotUnique => e
    e
  end
  { first: first.persisted?, error: err ? "unique_violation" : "ok",
    message_has_column: err ? err.message.include?("race_key") : false }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
