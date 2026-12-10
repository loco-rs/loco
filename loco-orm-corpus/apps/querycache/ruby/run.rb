# querycache, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "tempfile"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base
  self.ignored_columns = ["secret"]
  attr_readonly :code
  validates :code, uniqueness: true
end

COUNTS = { selects_executed: 0, selects_cached: 0, writes: 0, all: 0 }
SELECT_SQL = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, p|
  next if p[:name] == "SCHEMA" || p[:name] == "TRANSACTION"

  sql = p[:sql].to_s.lstrip.upcase
  COUNTS[:all] += 1
  if sql.start_with?("SELECT")
    p[:cached] ? COUNTS[:selects_cached] += 1 : COUNTS[:selects_executed] += 1
    SELECT_SQL << p[:sql]
  elsif sql.start_with?("INSERT", "UPDATE", "DELETE")
    COUNTS[:writes] += 1
  end
end
SCHEMA = [0]
ActiveSupport::Notifications.subscribe("sql.active_record") { |*, p| SCHEMA[0] += 1 if p[:name] == "SCHEMA" }

def reset
  COUNTS.each_key { |k| COUNTS[k] = 0 }
  SELECT_SQL.clear
  SCHEMA[0] = 0
end

def counts
  { selects_executed: COUNTS[:selects_executed], selects_cached: COUNTS[:selects_cached], writes: COUNTS[:writes] }
end

STEPS = {}

STEPS["Q01"] = lambda do
  reset
  Item.cache do
    Item.count; Item.count
    Item.where(code: "a").to_a; Item.where(code: "a").to_a
  end
  counts
end

STEPS["Q02"] = lambda do
  reset
  Item.cache do
    Item.count; Item.count
    Item.where(code: "c").update_all(qty: 9)
    Item.count; Item.count
  end
  counts
end

STEPS["Q03"] = lambda do
  reset
  Item.cache do
    Item.count
    Item.uncached { Item.count; Item.count }
    Item.count
  end
  counts
end

STEPS["Q04"] = lambda do
  pool = ActiveRecord::Base.connection_pool
  pool.schema_reflection.clear!
  Item.reset_column_information
  reset
  Item.upsert({ code: "q4a", qty: 4 }, unique_by: :code)
  cold = SCHEMA[0]
  file = Tempfile.new(["sc", ".yml"]).path
  pool.schema_reflection.dump_to(pool, file)
  pool.schema_reflection.clear!
  Item.reset_column_information
  pool.schema_reflection = ActiveRecord::ConnectionAdapters::SchemaReflection.new(file)
  reset
  Item.upsert({ code: "q4b", qty: 4 }, unique_by: :code)
  loaded = SCHEMA[0]
  { loaded_fewer: loaded < cold }
end

STEPS["Q05"] = lambda do
  reset
  Item.first
  { columns: Item.column_names, secret_selected: SELECT_SQL.any? { |s| s.include?("secret") } }
end

STEPS["Q06"] = lambda do
  item = Item.find_by!(code: "b")
  item.update!(code: "zzz", qty: 7)
  after = Item.find(item.id)
  { code: after.code, qty: after.qty }
end

STEPS["Q07"] = lambda do
  rows = Item.readonly.order(:code).to_a
  { count: rows.size, readonly: rows.all?(&:readonly?), codes: rows.map(&:code) }
end

STEPS["Q08"] = lambda do
  Item.order(:code).pluck(:code, :qty)
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
