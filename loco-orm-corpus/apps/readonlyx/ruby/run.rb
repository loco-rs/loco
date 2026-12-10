# Readonlyx, ActiveRecord side (XF, D2502). `ruby run.rb <sqlite-path|pg-url> [RO01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

unless DIALECT == :postgres
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2026, 12, 10, 12, 0, 0)
class << Time
  def now(**) = NOW.dup
end

class Owner < ActiveRecord::Base
  has_many :gadgets
end

class Gadget < ActiveRecord::Base
  belongs_to :owner
  attr_readonly :ship
end

def ts(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def row(id)
  g = Gadget.find(id)
  [g.id, g.name, g.ship, g.qty, ts(g.updated_at)]
end

# What a write on `g` answers: the class of the error Rails raises, else "ok".
def outcome
  yield
  "ok"
rescue ActiveRecord::ReadOnlyRecord
  "read_only_record"
rescue ActiveRecord::ActiveRecordError => e
  e.message.include?("readonly") ? "error: readonly attribute" : e.class.name
end

STEPS = {}

STEPS["RO01"] = lambda do
  g = Gadget.readonly.order(:id).first
  qty = g.qty
  { readonly: g.readonly?, qty: qty,
    save: outcome { g.qty = 9; g.save }, destroy: outcome { g.destroy }, touch: outcome { g.touch },
    update_column: outcome { g.update_column(:qty, 9) }, update_columns: outcome { g.update_columns(qty: 9) },
    row: row(1) }
end

# `increment!` goes through `update_counters`, a class-level UPDATE: Rails does not check `readonly?` there.
STEPS["RO01b"] = lambda do
  g = Gadget.readonly.order(:id).first
  { increment: outcome { g.increment!(:qty) }, row: row(1) }
end

STEPS["RO02"] = lambda do
  g = Gadget.readonly.readonly(false).order(:id).first
  g.update!(qty: 5)
  { readonly: g.readonly?, qty: g.qty, row: row(1) }
end

STEPS["RO03"] = lambda do
  g = Gadget.joins(:owner).order(:id).first
  g.update!(qty: 6)
  ro = Gadget.joins(:owner).readonly.order(:id).first
  ro_qty = ro.qty
  { joins_readonly: Gadget.joins(:owner).order(:id).first.readonly?, after_write: g.qty, joins_readonly_scope: ro.readonly?,
    save: outcome { ro.qty = 1; ro.save }, qty: ro_qty, row: row(1) }
end

STEPS["RO04"] = lambda do
  g = Gadget.find(2)
  g.readonly!
  before = g.qty
  copy = g.dup
  { readonly: g.readonly?, qty: before, save: outcome { g.qty = 8; g.save }, dup_readonly: copy.readonly?,
    dup_saved: Gadget.find(2).tap { |x| x.update!(qty: 7) }.qty, row: row(2) }
end

STEPS["RO05"] = lambda do
  g = Gadget.find(3)
  g.update(ship: "Other", name: "g3b")
  col = outcome { Gadget.find(3).update_column(:ship, "Other") }
  { update_ship: Gadget.find(3).ship == "Pearl" ? "ignored" : "written", update_column_ship: col, name: Gadget.find(3).name,
    ship: Gadget.find(3).ship, row: row(3) }
end

STEPS["RO06"] = lambda do
  { gadgets: Gadget.order(:id).map { |g| [g.id, g.owner_id, g.name, g.ship, g.qty] }, owners: Owner.order(:id).map { |o| [o.id, o.name] } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
