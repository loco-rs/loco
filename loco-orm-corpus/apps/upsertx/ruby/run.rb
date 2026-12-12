# upsertx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Part < ActiveRecord::Base
  self.record_timestamps = false
end

def part(sku, code, name, qty, price) = { sku: sku, code: code, name: name, qty: qty, price: price }
def rows = Part.order(:id).map { |p| [p.id, p.sku, p.code, p.name, p.qty, p.price] }
def code_index = ActiveRecord::Base.connection.indexes("parts").find { |i| i.columns == ["code"] }.name

STEPS = {}

STEPS["X01"] = lambda do
  r = Part.insert_all([part("p1", "c9", "dupe", 1, 1), part("p4", "c4", "new4", 4, 40)])
  { inserted: r.length, rows: rows }
end

STEPS["X02"] = lambda do
  Part.upsert_all([part("p2", "c2", "gadget2", 21, 210), part("p5", "c5", "new5", 5, 50)], unique_by: :sku)
  rows
end

STEPS["X03"] = lambda do
  Part.upsert_all([part("p1", "c1", "changed", 99, 999), part("p6", "c6", "new6", 6, 60)],
                  unique_by: :sku, update_only: [:qty])
  rows
end

STEPS["X04"] = lambda do
  Part.upsert_all([part("zz", "c3", "viacode", 33, 330)], unique_by: code_index)
  rows
end

STEPS["X05"] = lambda do
  r = Part.upsert_all([part("p2", "c2", "gadget2", 22, 210), part("p7", "c7", "new7", 7, 70)],
                      unique_by: :sku, returning: %w[id sku])
  ids = r.rows.map { |id, sku| [id, sku] }.sort_by(&:to_s)
  ok = begin
    Part.upsert_all([part("p8", "c8", "new8", 8, 80)], unique_by: :sku, returning: false)
    true
  rescue ActiveRecord::ActiveRecordError
    false
  end
  { returning: ids, no_returning_ok: ok }
end

STEPS["X06"] = lambda do
  Part.upsert_all([part("p1", "c1", "x", 5, 0), part("p3", "zz", "x", 7, 0)], unique_by: :sku,
                  on_duplicate: Arel.sql("qty = parts.qty + excluded.qty"))
  rows
end

STEPS["X07"] = lambda { rows }

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
