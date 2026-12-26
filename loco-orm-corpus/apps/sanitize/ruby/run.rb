# sanitize, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base; end

def run(rel)
  { sql: rel.to_sql, ids: rel.order(:id).pluck(:id) }
end

def arr(*a)
  Item.sanitize_sql_array(a)
end

STEPS = {}

STEPS["S01"] = -> { run(Item.where("name = ?", "o'brien")) }

STEPS["S02"] = -> { run(Item.where("qty > :min AND qty < :max AND qty != :min", min: 1, max: 9)) }

STEPS["S03"] = lambda do
  {
    list: run(Item.where("id IN (?)", [1, 3, 5])),
    empty: run(Item.where("id IN (?)", [])),
    named: run(Item.where("id IN (:ids)", ids: [2, 4]))
  }
end

STEPS["S04"] = lambda do
  {
    between: run(Item.where(qty: 1..3)),
    endless: run(Item.where(qty: 2..)),
    beginless: run(Item.where(qty: ..3)),
    exclusive: run(Item.where(qty: 1...3))
  }
end

STEPS["S05"] = lambda do
  pct = "#{Item.sanitize_sql_like('100%')}%"
  under = "#{Item.sanitize_sql_like('a_b', '!')}%"
  slash = "#{Item.sanitize_sql_like('back\\')}%"
  {
    pct: Item.sanitize_sql_like("100%"),
    bang: Item.sanitize_sql_like("a_b!", "!"),
    pct_where: run(Item.where("name LIKE ?", pct)),
    under_where: run(Item.where("name LIKE ? ESCAPE '!'", under)),
    slash_where: run(Item.where("name LIKE ? ESCAPE '\\'", slash))
  }
end

STEPS["S06"] = lambda do
  {
    plain: arr("a = ? AND b = ?", "x'y", 1),
    list: arr("id IN (?)", [1, 2]),
    named_nil: arr("a = :a", { a: nil }),
    cast: arr("a::text = :a", { a: "v" })
  }
end

STEPS["S07"] = lambda do
  {
    field: Item.sanitize_sql_for_order([Arel.sql("field(id, ?)"), [3, 1, 2]]).to_s,
    desc: Item.sanitize_sql_for_order([Arel.sql("name = ? DESC"), "x"]).to_s
  }
end

STEPS["S08"] = lambda do
  err = begin
    Item.order("name; drop table items").to_a
    nil
  rescue ActiveRecord::UnknownAttributeReference => e
    e.class.name.split("::").last
  end
  { order_raw: err }
end

STEPS["S09"] = lambda do
  {
    quote: arr("?", "it's"),
    backslash: arr("?", "a\\b"),
    date: arr("?", Date.new(2026, 3, 1)),
    time: arr("?", Time.utc(2026, 3, 1, 12, 0, 0)),
    true: arr("?", true),
    false: arr("?", false),
    nil: arr("?", nil),
    float: arr("?", 1.5),
    decimal: arr("?", BigDecimal("12.50")),
    int: arr("?", -7)
  }
end

STEPS["S10"] = lambda do
  next "n/a: sqlite LIKE case sensitivity (D696)" if DIALECT == :sqlite

  t = Item.arel_table
  {
    like: run(Item.where(t[:name].matches("a%", nil, true))),
    ilike: run(Item.where(t[:name].matches("a%")))
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
