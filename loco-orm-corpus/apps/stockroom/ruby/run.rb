# Stockroom, ActiveRecord side (KPI 17, D1116). `ruby run.rb <db> [I01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)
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

class Location < ActiveRecord::Base
  belongs_to :parent, class_name: "Location", optional: true
  has_many :children, class_name: "Location", foreign_key: :parent_id
  has_many :moves, class_name: "StockMove"
end
class Item < ActiveRecord::Base
  attribute :attrs, :json
  has_many :moves, class_name: "StockMove"
end
class StockMove < ActiveRecord::Base
  self.table_name = "moves"
  attribute :meta, :json
  belongs_to :item
  belongs_to :location
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def rows(sql) = ActiveRecord::Base.connection.select_rows(sql)
def d(x, s)
  r = BigDecimal(x.to_s).round(s, :half_up)
  i, f = r.to_s("F").split(".")
  s.zero? ? i : "#{i}.#{(f || "").ljust(s, "0")[0, s]}"
end
def item_json(i) = [i.id, i.sku, i.kind, d(i.price, 2), i.qty, i.attrs]
def num(col, key) = Arel.sql("CAST(#{col} ->> '#{key}' AS DOUBLE PRECISION)")

STEPS = {}

STEPS["I01"] = lambda do
  grey = Item.where("attrs ->> 'color' = 'grey'").order(:sku).pluck(:sku)
  no_color = Item.where("attrs ->> 'color' IS NULL").order(:sku).pluck(:sku)
  heavy = Item.where("CAST(attrs ->> 'weight' AS DOUBLE PRECISION) > 0.5").count
  hazard = IS_PG ? "attrs ->> 'hazard' = 'true'" : "attrs ->> 'hazard' = 1"
  hazardous = Item.where(hazard).order(:sku).pluck(:sku)
  w = "CAST(attrs -> 'dims' ->> 'w' AS DOUBLE PRECISION)"
  widest = Item.where("#{w} IS NOT NULL").order(Arel.sql("#{w} DESC"), :sku).pluck(:sku)
  ham = Item.find_by!(sku: "HAM-1")
  ham.update!(attrs: { "color" => "green", "tags" => %w[steel hand new], "dims" => { "w" => 31, "h" => 4 } })
  after = Item.find_by!(sku: "HAM-1")
  { grey: grey, no_color: no_color, heavy: heavy, hazardous: hazardous, widest: widest, ham: after.attrs }
end

STEPS["I02"] = lambda do
  root = Location.find_by!(name: "Warehouse")
  tree = Arel.sql(
    "SELECT id, 0 AS depth FROM locations WHERE id = #{root.id.to_i} UNION ALL " \
    "SELECT l.id, t.depth + 1 FROM locations l INNER JOIN tree t ON l.parent_id = t.id"
  )
  rows = Location.with_recursive(tree: tree).joins("INNER JOIN tree ON tree.id = locations.id")
                 .order("tree.depth", "locations.name").pluck("locations.name", "tree.depth")
  { rows: rows, deepest: rows.map(&:last).max }
end

STEPS["I03"] = lambda do
  totals = StockMove.group(:item_id).select("item_id, SUM(delta) AS net, COUNT(*) AS n")
  rows = Item.with(item_totals: totals).joins("INNER JOIN item_totals ON item_totals.item_id = items.id")
             .where("item_totals.net > 100").order(:sku)
             .pluck("items.sku", "item_totals.net", "item_totals.n")
  { rows: rows.map { |sku, net, n| [sku, net&.to_i, n.to_i] } }
end

STEPS["I04"] = lambda do
  per_item = "PARTITION BY item_id ORDER BY id"
  sql = "SELECT id, item_id, delta, SUM(delta) OVER (#{per_item}), LAG(delta) OVER (#{per_item}), " \
        "ROW_NUMBER() OVER (#{per_item}), NTILE(4) OVER (ORDER BY id), " \
        "FIRST_VALUE(delta) OVER (#{per_item} ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING), " \
        "SUM(delta) OVER (ORDER BY id ROWS BETWEEN 1 PRECEDING AND CURRENT ROW) FROM moves ORDER BY id"
  { rows: rows(sql).map { |r| r.map { |v| v.nil? ? nil : v.to_i } } }
end

STEPS["I05"] = lambda do
  shelf = Location.find_by!(name: "Shelf A1")
  out = nil
  ActiveRecord::Base.transaction do
    res = Item.insert_all([
      { sku: "TAP-1", name: "Tape", kind: "packaging", price: BigDecimal("3.25"), qty: 80, created_at: NOW, updated_at: NOW,
        attrs: { "color" => "brown", "tags" => ["sticky"], "weight" => 0.2 } },
      { sku: "DRL-1", name: "Drill", kind: "tool", price: BigDecimal("89.99"), qty: 5, created_at: NOW, updated_at: NOW,
        attrs: { "color" => "red", "tags" => [], "dims" => { "w" => 22, "h" => 8 }, "hazard" => false } },
      { sku: "WSH-8", name: "Washer M8", kind: "part", price: BigDecimal("0.05"), qty: 5000, created_at: NOW, updated_at: NOW,
        attrs: { "tags" => ["m8"], "weight" => 0.01 } }
    ], returning: %w[id])
    items = Item.where(id: res.rows.flatten).order(:id).to_a
    mres = StockMove.insert_all(items.each_with_index.map do |i, n|
      h = { item_id: i.id, location_id: shelf.id, delta: i.qty, unit_cost: (i.price * BigDecimal("0.6")), moved_at: NOW, meta: nil }
      h[:meta] = { "po" => "P9", "batch" => { "id" => 9, "ok" => false } } if n == 1
      h
    end, returning: %w[id])
    moves = StockMove.where(id: mres.rows.flatten).order(:id).to_a
    out = [items, moves]
  end
  { items: out[0].map { |i| item_json(i) },
    moves: out[1].map { |m| [m.delta, d(m.unit_cost, 4), m.meta] },
    total: Item.count }
end

STEPS["I06"] = lambda do
  res = Item.upsert_all([
    { sku: "HAM-1", name: "Hammer", kind: "tool", price: BigDecimal("13.00"), qty: 10,
      attrs: { "color" => "x" }, created_at: NOW, updated_at: NOW },
    { sku: "LMP-1", name: "Lamp", kind: "tool", price: BigDecimal("24.50"), qty: 3,
      attrs: { "color" => "white", "tags" => ["led"] }, created_at: NOW, updated_at: NOW }
  ], unique_by: :sku, on_duplicate: Arel.sql("price = excluded.price, qty = items.qty + excluded.qty, updated_at = excluded.updated_at"),
     returning: %w[id])
  rows = Item.where(id: res.rows.flatten).order(:id).map { |i| item_json(i) }
  { rows: rows, count: Item.count }
end

STEPS["I07"] = lambda do
  repriced = StockMove.joins(:item).where(items: { kind: "packaging" }).update_all("unit_cost = items.price")
  removed = StockMove.joins(:item).where(items: { kind: "fluid" }).delete_all
  bumped = Item.where(kind: "part").update_all("qty = qty + 5")
  costs = StockMove.joins(:item).where(items: { kind: "packaging" }).order("moves.id")
                   .map { |m| [m.delta, d(m.unit_cost, 4)] }
  parts = Item.where(kind: "part").order(:sku).pluck(:sku, :qty)
  { repriced: repriced, removed: removed, bumped: bumped, costs: costs, parts: parts, moves: StockMove.count }
end

STEPS["I08"] = lambda do
  shelf = Location.find_by!(name: "Shelf A2")
  ham = Item.find_by!(sku: "HAM-1")
  saw = Item.find_by!(sku: "SAW-1")
  ok = failed = nil
  ActiveRecord::Base.transaction do
    Item.where(sku: "HAM-1").update_all("qty = qty - 1")
    Item.transaction(requires_new: true) do
      StockMove.create!(item_id: saw.id, location_id: shelf.id, delta: -3, unit_cost: BigDecimal("17.00"), moved_at: NOW)
    end
    ok = true
    begin
      Item.transaction(requires_new: true) do
        Item.where(sku: "HAM-1").update_all(qty: 0)
        Item.create!(sku: "HAM-1", name: "Dup", kind: "tool", price: BigDecimal("1"), qty: 1, attrs: {})
      end
      failed = false
    rescue ActiveRecord::RecordNotUnique
      failed = true
    end
  end
  after_commit = Item.find(ham.id).qty
  Item.transaction do
    Item.where(sku: "SAW-1").update_all(qty: 0)
    StockMove.where(item_id: saw.id).delete_all
    raise ActiveRecord::Rollback
  end
  { nested_ok: ok, nested_failed: failed, ham_qty: after_commit,
    saw_qty: Item.find(saw.id).qty, saw_moves: StockMove.where(item_id: saw.id).count }
end

STEPS["I09"] = lambda do
  tools = Item.where(kind: "tool").order(:sku).pluck(:sku)
  some = Item.where(kind: %w[fluid packaging]).count
  not_part = Item.where.not(kind: "part").count
  before = Item.group(:kind).order(:kind).count.to_a
  moved = Item.where(kind: "fluid").where("qty > 30").update_all(kind: "part")
  after = Item.group(:kind).order(:kind).count.to_a
  { tools: tools, some: some, not_part: not_part, before: before, moved: moved, after: after }
end

STEPS["I10"] = lambda do
  by_kind = Item.group(:kind).order(:kind).sum("price * qty").map { |k, v| [k, v.nil? ? nil : d(v, 2)] }
  avg_cost = StockMove.where("delta > 0").group(:item_id).order(:item_id).average(:unit_cost)
                      .map { |i, v| [i, v.nil? ? nil : d(v, 4)] }
  items = Item.order(:sku).to_a
  tax = BigDecimal("1.075")
  gross = items.map { |i| [i.sku, d(i.price * tax, 2), d(i.price * i.qty, 2)] }
  total = items.sum(BigDecimal("0")) { |i| i.price * i.qty }
  cheapest = Item.order(:price).limit(2).map { |i| [i.sku, d(i.price, 2)] }
  { by_kind: by_kind, avg_cost: avg_cost, gross: gross, total: d(total, 2), cheapest: cheapest }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
