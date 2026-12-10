# Decimalx, ActiveRecord side (D2804). `ruby run.rb <db> [C01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "bigdecimal"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Line < ActiveRecord::Base
  validates :price, numericality: { greater_than: 0 }, allow_nil: true
end

# [Rails class, value]: a BigDecimal to six places, a Float to six, the rest as is.
def tv(v)
  case v
  when BigDecimal then ["BigDecimal", v.round(6).to_s("F")]
  when Float then ["Float", v.round(6)]
  when Integer then ["Integer", v]
  when nil then ["NilClass", nil]
  else [v.class.name, v]
  end
end
def d(s) = BigDecimal(s)
def line(id) = Line.find(id)
def raw(id) = Line.connection.select_rows("SELECT CAST(price AS TEXT), CAST(rate AS TEXT), ratio FROM lines WHERE id = #{id}").first.map { |v| v.is_a?(String) ? v.to_f : v }
def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

# C01 assigning more digits than the scale: the value the record holds after the write rounds half up (the column's scale).
STEPS["C01"] = lambda do
  out = {}
  { up: "12.345", down: "12.344", neg: "-12.345", exact: "12.5", integer: 7, float: 1.005, big: d("99999.999"), exp: "1e2", long: "0.1234567891" }.each do |k, v|
    l = Line.new(name: "c01", qty: 0, price: v)
    l.save!(validate: false)
    out[k] = tv(l.price)
  end
  l = Line.new(name: "c01", qty: 0, rate: "1234567.8912345")
  l.save!(validate: false)
  out[:rate] = tv(l.rate)
  out
end

# C02 saved and read back: the stored text and the object.
STEPS["C02"] = lambda do
  l = Line.create!(name: "c02", price: "12.345", rate: "3.1415926535", qty: 1, ratio: 0.1 + 0.2)
  r = Line.find(l.id)
  { saved: [tv(l.price), tv(l.rate)], read: [tv(r.price), tv(r.rate), tv(r.ratio)], raw: raw(l.id) }
end

# C03 a float column against a decimal column: 0.1 + 0.2.
STEPS["C03"] = lambda do
  r = Line.find(3)
  { float_sum: tv(Line.where(id: [3, 4]).sum(:ratio)), decimal_sum: tv(Line.where(id: [3, 4]).sum(:price)), float_eq: ids(Line.where(ratio: 0.3)), decimal_eq: ids(Line.where(price: d("0.30"))),
    row: [tv(r.ratio), tv(r.price), tv(r.price + Line.find(4).price)], float_plus: tv(r.ratio + Line.find(4).ratio) }
end

# C04 the aggregates and the class they return.
STEPS["C04"] = lambda do
  { sum: tv(Line.sum(:price)), avg: tv(Line.average(:price)), min: tv(Line.minimum(:price)), max: tv(Line.maximum(:price)), count: Line.count(:price),
    sum_rate: tv(Line.sum(:rate)), avg_ratio: tv(Line.average(:ratio)), sum_qty: tv(Line.sum(:qty)), avg_qty: tv(Line.average(:qty)),
    sum_empty: tv(Line.where(id: 0).sum(:price)), avg_empty: tv(Line.where(id: 0).average(:price)), sum_expr: ["Float", Line.sum("price * qty").to_f.round(6)] }
end

# C05 where with strings, decimals, floats and ranges.
STEPS["C05"] = lambda do
  { str: ids(Line.where(price: "1.5")), str_zero: ids(Line.where(price: "1.50")), dec: ids(Line.where(price: d("19.99"))), float: ids(Line.where(price: 0.1)), int: ids(Line.where(price: 0)),
    range: ids(Line.where(price: d("0.1")..d("2"))), gt: ids(Line.where("price > ?", d("1.5"))), rate_str: ids(Line.where(rate: "0.123456")), rate_long: ids(Line.where(rate: "0.1234561")),
    in: ids(Line.where(price: [d("0.10"), "19.99"])), nil: ids(Line.where(price: nil)) }
end

# C06 numericality on a decimal: bounds, text, nil.
STEPS["C06"] = lambda do
  r = ->(v) { l = Line.new(name: "c06", qty: 1, price: v); [l.valid?, l.errors.full_messages] }
  { zero: r.("0"), neg: r.("-1"), small: r.("0.004"), small_up: r.("0.005"), ok: r.("0.01"), nil: r.(nil), big: r.(d("123456.789")) }
end

# C07 trailing zeros, negative zero, exponents and what is stored.
STEPS["C07"] = lambda do
  out = {}
  { zero: "0", negzero: "-0", trail: "1.50", lead: "007.5", exp: "1.5e1", tiny: "0.001", round_to_zero: "0.004", half: "0.005", neg_half: "-0.005" }.each do |k, v|
    l = Line.new(name: "c07", qty: 0, price: v == "0" || v == "-0" || v == "0.004" || v == "0.001" ? nil : v)
    l.save!(validate: false)
    out[k] = tv(Line.find(l.id).price)
  end
  out
end

# C08 update_all with an expression; increment!; the results of arithmetic.
STEPS["C08"] = lambda do
  Line.where(id: 1).update_all("price = price * 1.1")
  a = tv(Line.find(1).price)
  Line.where(id: 2).update_all("price = price + 0.005")
  b = tv(Line.find(2).price)
  l = Line.find(3)
  l.update!(price: l.price * 3)
  { times: a, plus: b, ruby: tv(Line.find(3).price), raw: [raw(1), raw(2)] }
end

# C09 ordering, grouping, distinct and plucking decimals.
STEPS["C09"] = lambda do
  { order: Line.order(:price, :id).pluck(:id), pluck: Line.order(:id).pluck(:price).map { |v| tv(v) }, distinct: Line.where.not(price: nil).distinct.order(:price).pluck(:price).map { |v| tv(v) },
    group: Line.where.not(price: nil).group(:price).order(:price).count.map { |k, n| [tv(k), n] }, max_by: ids(Line.where(price: Line.maximum(:price))), pairs: Line.order(:id).pluck(:price, :rate).map { |a, b| [tv(a), tv(b)] } }
end

# C10 as_json and to_json of a decimal (Rails prints a string), and inspect.
STEPS["C10"] = lambda do
  l = line(2)
  { as_json: l.as_json.slice("price", "rate", "ratio"), to_s: [l.price.to_s, l.price.to_s("F"), l.rate.to_s("F")], pluck_json: Line.order(:id).limit(2).pluck(:price).as_json }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
