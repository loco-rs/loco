# upsertx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base; end

def rows
  Item.order(:sku).pluck(:sku, :name, :qty, :price, :note)
end

def row(sku, name, qty, price = 0.0, note = nil) = { sku: sku, name: name, qty: qty, price: price, note: note }

def label
  yield
  nil
rescue ActiveRecord::RecordNotUnique
  "unique_violation"
rescue ActiveRecord::StatementInvalid
  "statement_invalid"
end

STEPS = {}

STEPS["U01"] = lambda do
  skipped = Item.insert_all([row("a", "alpha2", 9), row("d", "delta", 4)])
  err = label { Item.insert_all!([row("b", "beta2", 9)]) }
  { after_skip: rows, err: err, ids: skipped.length }
end

STEPS["U02"] = lambda do
  Item.upsert_all([row("a", "alpha", 10, 9.5, "x"), row("z", "zeta", 26)], unique_by: :sku)
  { rows: rows }
end

STEPS["U03"] = lambda do
  Item.upsert_all([row("a", "alpha", 77), row("y", "yota", 25)], unique_by: :sku, on_duplicate: :skip)
  { rows: rows }
end

STEPS["U04"] = lambda do
  Item.upsert_all([row("a", "ignored", 5, 9.9, "ignored"), row("c", "ignored", 6, 9.9, "ignored")],
                  unique_by: :sku, update_only: [:qty])
  { rows: rows }
end

STEPS["U05"] = lambda do
  Item.upsert_all([row("a", "alpha", 100)], unique_by: :sku, on_duplicate: Arel.sql("qty = items.qty + excluded.qty"))
  { rows: rows }
end

STEPS["U06"] = lambda do
  Item.upsert_all([row("b2", "gamma", 33)], unique_by: :index_items_on_name)
  by_name = rows
  err = label { Item.upsert_all([row("c", "other", 1)], unique_by: :index_items_on_name) }
  { by_name: by_name, wrong_target: err ? "error" : nil }
end

STEPS["U07"] = lambda do
  none = Item.upsert_all([row("a", "alpha", 1)], unique_by: :sku, returning: false)
  cols = Item.upsert_all([row("a", "alpha", 2), row("q", "quebec", 17)], unique_by: :sku, returning: %w[sku qty])
  { none: none.rows, cols: cols.rows.sort, columns: cols.columns }
end

STEPS["U08"] = lambda do
  Item.upsert(row("a", "alpha", 5, 5.5, "u"), unique_by: :sku)
  Item.upsert(row("m", "mike", 13), unique_by: :sku)
  { rows: rows }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
