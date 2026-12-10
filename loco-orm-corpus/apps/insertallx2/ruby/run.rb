# Insertallx2, ActiveRecord side (D2005). `ruby run.rb <db> [X01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require_relative "../../stats"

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

class Item < ActiveRecord::Base; end
class Stamped < ActiveRecord::Base
  self.table_name = "stamped"
end

def err(&block)
  block.call
  nil
rescue ActiveRecord::RecordNotUnique then "RecordNotUnique"
rescue ActiveRecord::NotNullViolation then "NotNullViolation"
rescue ArgumentError then "ArgumentError"
end

def table = Item.order(:id).map { |r| [r.id, r.sku, r.code, r.qty, r.active] }
def row(sku, code, qty) = { sku: sku, code: code, qty: qty, active: true }

STEPS = {}

STEPS["X01"] = lambda do
  e = err { Item.insert_all!([row("n1", "c10", 1), row("n2", "c1", 2)]) }
  { error: e, table: table }
end
STEPS["X02"] = lambda do
  r = Item.insert_all([row("n1", "c10", 1), row("n2", "c1", 2), row("n3", "c11", 3)], returning: %w[id])
  { ids: r.rows.flatten, table: table }
end
STEPS["X03"] = lambda do
  r = Item.insert_all!([row("r1", "c20", 7), row("r2", "c21", 8)], returning: %w[id sku qty])
  r.rows
end
STEPS["X04"] = lambda do
  refused = err { Item.insert_all([]) } == "ArgumentError"
  { refused: refused, count: Item.count }
end
STEPS["X05"] = lambda do
  Item.upsert_all([row("s1", "c30", 40), row("s9", "c31", 41)], unique_by: :index_items_on_sku_active, update_only: [:qty])
  table
end
STEPS["X06"] = lambda do
  r = Item.upsert_all([row("u1", "c1", 90), row("u2", "c40", 91)], unique_by: :code, returning: %w[code sku qty])
  r.rows
end
STEPS["X07"] = lambda do
  Item.upsert_all([row("w1", "c2", 10)], unique_by: :code, on_duplicate: Arel.sql("qty = items.qty + excluded.qty"))
  c2 = Item.find_by(code: "c2")
  [c2.qty, c2.sku]
end
STEPS["X08"] = lambda do
  before = Item.count
  e = err { Item.insert_all!([{ sku: "x" }]) }
  { error: e, added: Item.count - before }
end
STEPS["X09"] = lambda do
  r = Item.insert_all!([{ code: "c50" }, { code: "c51" }], returning: %w[id])
  Item.where(id: r.rows.flatten).order(:id).map { |i| [i.sku, i.qty, i.active] }
end
STEPS["X10"] = lambda do
  Item.insert_all!([row("z1", "c60", 1), row("z2", "c61", 2), row("z3", "c62", 3)], returning: false)
  3
end
STEPS["X11"] = lambda do
  given = Time.at(1_700_000_000).utc
  Stamped.insert_all!([{ name: "kept", created_at: given, updated_at: given }], record_timestamps: false)
  Stamped.insert_all!([{ name: "stamped", created_at: given, updated_at: given }])
  kept = Stamped.find_by(name: "kept")
  stamped = Stamped.find_by(name: "stamped")
  { kept: kept.created_at == given && kept.updated_at == given, stamped_moved: stamped.created_at != given }
end
STEPS["X12"] = lambda do
  given = Time.at(1_600_000_000).utc
  Stamped.upsert_all([{ name: "kept", created_at: given, updated_at: given }], unique_by: :name, record_timestamps: false)
  kept = Stamped.find_by(name: "kept")
  { updated_kept: kept.updated_at == given, created_kept: kept.created_at == given }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
