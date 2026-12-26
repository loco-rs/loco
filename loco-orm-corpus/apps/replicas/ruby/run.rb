# Replicas, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [R01 ..]` prints one
# {"step","value"} line per step. connects_to gives the writing and reading roles a pool each on the
# same database; connected_to(role: :reading) refuses writes (ReadOnlyError).
require "active_record"
require "json"

path, *wanted = ARGV

def db_config(path, replica)
  base = if path.start_with?("postgres://", "postgresql://")
           { url: path }
         else
           { adapter: "sqlite3", database: path, timeout: 60_000, default_transaction_mode: :immediate }
         end
  base.merge(pool: 8, replica: replica)
end

class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
ApplicationRecord.connects_to database: { writing: db_config(path, false), reading: db_config(path, true) }

class Item < ApplicationRecord; end

def label(e)
  case e
  when ActiveRecord::ReadOnlyError then "read_only"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  else "#{e.class}:#{e.message}"
  end
end

# nil when the block returns, the label when it raises
def failed
  yield
  nil
rescue StandardError => e
  label(e)
end

def as(role, &blk) = ApplicationRecord.connected_to(role: role, &blk)
def names = Item.order(:id).pluck(:name)
def qty(name) = Item.find_by(name: name)&.qty

STEPS = {}

STEPS["R01"] = lambda do
  as(:writing) { Item.create!(name: "fig", qty: 1) }
  as(:reading) { { "reading_sees" => qty("fig"), "names" => names } }
end

STEPS["R02"] = lambda do
  as(:reading) do
    { "big" => Item.where("qty >= 5").order(:name).pluck(:name), "count" => Item.count,
      "first" => Item.order(:id).first&.name }
  end
end

STEPS["R03"] = lambda do
  err = as(:reading) { failed { Item.create!(name: "kiwi", qty: 1) } }
  { "error" => err, "stored" => as(:writing) { qty("kiwi") } }
end

STEPS["R04"] = lambda do
  apple = as(:writing) { Item.find_by(name: "apple") }
  err = as(:reading) { failed { apple.update!(qty: 99) } }
  { "error" => err, "qty" => as(:writing) { qty("apple") } }
end

STEPS["R05"] = lambda do
  pear = as(:writing) { Item.find_by(name: "pear") }
  err = as(:reading) { failed { pear.destroy! } }
  { "error" => err, "left" => as(:writing) { names.include?("pear") } }
end

STEPS["R06"] = lambda do
  u = as(:reading) { failed { Item.where("qty > 0").update_all(qty: 0) } }
  d = as(:reading) { failed { Item.where("qty > 0").delete_all } }
  { "update_all" => u, "delete_all" => d, "qty" => as(:writing) { qty("plum") } }
end

STEPS["R07"] = lambda do
  as(:reading) do
    c = ApplicationRecord.connection
    { "insert" => failed { c.execute("INSERT INTO items (name, qty) VALUES ('raw', 1)") },
      "select" => failed { c.execute("SELECT 1") },
      "explain" => failed { c.execute("EXPLAIN SELECT * FROM items") } }
  end
end

STEPS["R08"] = lambda do
  r = nil
  as(:reading) do
    a = failed { Item.create!(name: "lime", qty: 1) }
    b = as(:writing) { failed { Item.create!(name: "lime", qty: 1) } }
    r = { "outer" => a, "inner" => b }
  end
  r.merge("stored" => as(:writing) { qty("lime") })
end

STEPS["R09"] = lambda do
  as(:writing) do
    a = as(:reading) { failed { Item.create!(name: "date", qty: 1) } }
    b = failed { Item.create!(name: "date", qty: 1) }
    { "inner" => a, "outer" => b }
  end
end

STEPS["R10"] = lambda do
  ApplicationRecord.while_preventing_writes do
    read = failed { Item.count }
    write = failed { Item.create!(name: "nut", qty: 1) }
    ok = ApplicationRecord.while_preventing_writes(false) { failed { Item.create!(name: "nut", qty: 1) } }
    { "read" => read, "write" => write, "nested_false" => ok }
  end
end

STEPS["R11"] = lambda do
  before = Item.count
  err = as(:reading) do
    failed do
      Item.transaction do
        Item.count
        Item.create!(name: "tx", qty: 1)
      end
    end
  end
  { "error" => err, "added" => Item.count - before }
end

STEPS["R12"] = lambda do
  as(:reading) do
    { "sum" => Item.sum(:qty), "max" => Item.maximum(:qty),
      "exists" => Item.exists?(name: "apple"), "missing" => Item.exists?(name: "nothing") }
  end
end

STEPS["R13"] = lambda do
  as(:writing) { Item.transaction { Item.create!(name: "mango", qty: 2) } }
  { "seen" => as(:reading) { qty("mango") } }
end

STEPS["R14"] = lambda do
  role = lambda do |r, prevent = false|
    blk = -> { [ApplicationRecord.current_role.to_s, ApplicationRecord.current_preventing_writes] }
    prevent ? as(r) { ApplicationRecord.while_preventing_writes(&blk) } : as(r, &blk)
  end
  { "writing" => role.call(:writing), "reading" => role.call(:reading), "prevented" => role.call(:writing, true) }
end

STEPS["R15"] = lambda do
  as(:reading) do
    { "find" => failed { Item.find(9999) }, "first" => !Item.find_by(name: "ghost").nil? }
  end
end

STEPS["R16"] = lambda do
  err = as(:reading) { failed { Item.new(name: "pecan", qty: 0).save! } }
  { "error" => err, "stored" => as(:writing) { qty("pecan") } }
end

STEPS["R17"] = lambda do
  as(:reading) do
    have = Item.find_or_create_by(name: "apple")
    missing = failed { Item.find_or_create_by!(name: "quince") }
    { "found" => !have.nil?, "missing" => missing }
  end
end

STEPS["R18"] = -> { as(:reading) { Item.order(:id).map { |i| [i.name, i.qty] } } }

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
