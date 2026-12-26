# rawsql, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base; end

def conn = ActiveRecord::Base.connection

STEPS = {}

STEPS["R01"] = lambda do
  Item.find_by_sql(["SELECT id, name FROM items WHERE qty > ? AND name LIKE ? ORDER BY id", 4, "b%"]).map { |r| [r.id, r.name] }
end

STEPS["R02"] = lambda do
  rs = conn.select_all("SELECT id, name, note, price FROM items ORDER BY id")
  { columns: rs.columns, rows: rs.rows }
end

STEPS["R03"] = lambda do
  { value: conn.select_value("SELECT COUNT(*) FROM items"), values: conn.select_values("SELECT name FROM items ORDER BY id"),
    rows: conn.select_rows("SELECT id, qty FROM items WHERE qty > 0 ORDER BY id") }
end

STEPS["R04"] = lambda do
  rs = conn.exec_query("SELECT id, name FROM items WHERE 1 = 0")
  { columns: rs.columns, rows: rs.rows.size }
end

STEPS["R05"] = lambda do
  { array: Item.sanitize_sql_array(["name = ? AND qty > ? AND note IS ?", "o'x", 3, nil]),
    like: Item.sanitize_sql_like("50%_off\\x"),
    named: Item.sanitize_sql_array(["qty BETWEEN :lo AND :hi", { lo: 1, hi: 9 }]) }
end

STEPS["R06"] = lambda do
  { string: conn.quote("it's"), int: conn.quote(42), negative: conn.quote(-7), float: conn.quote(2.5),
    nan: conn.quote(Float::NAN), inf: conn.quote(Float::INFINITY), true: conn.quote(true), false: conn.quote(false) }
end

STEPS["R07"] = lambda do
  updated = conn.exec_update("UPDATE items SET qty = qty + 1 WHERE qty > 5")
  deleted = conn.exec_delete("DELETE FROM items WHERE qty = 0")
  id = conn.insert("INSERT INTO items (name, qty) VALUES ('omega', 9)", nil, "id")
  # `insert_returning: false` still answers the new id (a pool must not lose it).
  read = conn.insert("INSERT INTO items (name, qty) VALUES ('sigma', 3)", nil, "id")
  { updated: updated, deleted: deleted, insert_id: id, read_back_id: read }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
