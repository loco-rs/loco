# Marketplace, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [M01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"
require "bigdecimal/util"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Seller < ActiveRecord::Base; end
class Listing < ActiveRecord::Base; end
class Order < ActiveRecord::Base; end

# Exact decimal string at `scale`, half away from zero (CONVENTIONS section 3).
def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def odec(x, scale)
  x.nil? ? nil : dec(x, scale)
end

def d(s)
  BigDecimal(s)
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::RangeError then "out_of_range"
  else "#{e.class}:#{e.message}"
  end
end

STEPS = {}

def listing_ids(rel)
  rel.order(:id).pluck(:id)
end

STEPS["M01"] = lambda do
  Listing.all.group_by(&:seller_id).sort.map do |sid, ls|
    ps = ls.map(&:price)
    [sid, ls.size, dec(ps.sum, 2), dec(ps.min, 2), dec(ps.max, 2), dec(ps.sum / ps.size, 4)]
  end
end

STEPS["M02"] = -> { listing_ids(Listing.where("price > ?", d("19.99"))) }

STEPS["M03"] = lambda do
  { "ten_ten" => listing_ids(Listing.where(price: d("10.10"))),
    "tenth" => listing_ids(Listing.where(price: d("0.1"))),
    "cheap" => listing_ids(Listing.where(price: d("0.99"))) }
end

STEPS["M04"] = -> { listing_ids(Listing.where(price: d("0.10")..d("20.00"))) }

STEPS["M05"] = lambda do
  Listing.where("weight >= ?", d("1.5")).order(:id).map { |l| [l.id, dec(l.weight, 3)] }
end

STEPS["M06"] = lambda do
  Order.all.group_by(&:listing_id).sort.map do |lid, os|
    ts = os.map(&:total)
    [lid, os.size, dec(ts.sum, 2), dec(ts.sum / ts.size, 4), dec(os.map(&:unit_price).sum, 2)]
  end
end

STEPS["M07"] = lambda do
  seller = Listing.pluck(:id, :seller_id).to_h
  Order.all.group_by { |o| seller[o.listing_id] }.sort.map do |sid, os|
    [sid, dec(os.sum(&:total), 2)]
  end
end

STEPS["M08"] = lambda do
  [%w[r1 10.005 0.0005], %w[r2 2.675 0.0015], %w[r3 0.004 0.0004],
   %w[r4 1.005 2.5555], %w[r5 7.125 0.1235]].map do |title, price, weight|
    made = Listing.create!(seller_id: 1, title: title, price: d(price), weight: d(weight),
                           tax_rate: d("0.0000"), stock: 1)
    back = Listing.find(made.id)
    [title, dec(back.price, 4), dec(back.weight, 4)]
  end
end

STEPS["M09"] = lambda do
  Listing.find(1).update!(price: d("3.455"))
  dec(Listing.find(1).price, 4)
end

STEPS["M10"] = lambda do
  n = Listing.where(seller_id: 3).update_all("price = price * 1.1")
  { "updated" => n, "prices" => Listing.where(seller_id: 3).order(:id).map { |l| dec(l.price, 4) } }
end

STEPS["M11"] = lambda do
  written = BigDecimal("0")
  out = Order.order(:id).map do |o|
    total = (o.qty * o.unit_price * (1 - o.discount)).round(2, :half_up)
    written += total
    o.update!(total: total)
    [o.id, dec(total, 2)]
  end
  { "totals" => out, "app_sum" => dec(written, 2), "sql_sum" => odec(Order.sum(:total), 2) }
end

STEPS["M12"] = lambda do
  { "sum" => Listing.sum(:stock), "avg" => odec(Listing.average(:stock), 4) }
end

STEPS["M13"] = lambda do
  none = Listing.where(id: 0)
  { "count" => none.count, "sum" => dec(none.sum(:price), 2), "avg" => odec(none.average(:price), 4),
    "min" => odec(none.minimum(:price), 2), "max" => odec(none.maximum(:price), 2) }
end

STEPS["M14"] = lambda do
  seller = Listing.pluck(:id, :seller_id).to_h
  Seller.order(:id).map do |s|
    gross = Order.all.select { |o| seller[o.listing_id] == s.id }.sum(&:total)
    raw = gross * s.fee_rate
    away = raw.round(2, :half_up)
    even = raw.round(2, :half_even)
    [s.name, dec(gross, 2), dec(raw, 6), dec(away, 2), dec(even, 2), dec(gross - away, 2)]
  end
end

STEPS["M15"] = lambda do
  Listing.order(price: :desc, id: :asc).limit(3).map { |l| [l.id, dec(l.price, 2)] }
end

# SQLite keeps a value past its column's range, where Loco refuses it as PostgreSQL does: undone, so
# that the rows after the step compare.
def undone_on_sqlite
  return yield unless DIALECT == :sqlite
  out = nil
  ActiveRecord::Base.transaction do
    out = yield
    raise ActiveRecord::Rollback
  end
  out
end

STEPS["M16"] = lambda do
  undone_on_sqlite do
    l = Listing.create!(seller_id: 1, title: "huge", price: d("99999999999.99"), weight: d("1"),
                        tax_rate: d("0"), stock: 1)
    { "stored" => dec(Listing.find(l.id).price, 2) }
  end
rescue StandardError => e
  { "error" => label(e) }
end

STEPS["M17"] = lambda do
  Listing.create!(seller_id: 1, title: "negative", price: d("-1.00"), weight: d("1"),
                  tax_rate: d("0"), stock: 1)
  { "error" => nil }
rescue StandardError => e
  { "error" => label(e) }
end

STEPS["M18"] = lambda do
  ls = Listing.where("id <= 9").order(:id).to_a
  rates = ls.map(&:tax_rate)
  { "tax" => ls.map { |l| [l.id, dec((l.price * l.tax_rate), 2)] },
    "avg_rate" => dec(rates.sum / rates.size, 6), "sum_rate" => dec(rates.sum, 4) }
end

STEPS["M19"] = lambda do
  Listing.order(price: :asc, id: :asc).limit(40).map { |l| [l.id, dec(l.price, 2)] }
end

STEPS["M20"] = lambda do
  gone = Order.where("total < ?", d("1")).delete_all
  { "deleted" => gone, "left" => Order.count, "sum" => odec(Order.sum(:total), 2) }
end

STEPS["M21"] = lambda do
  # The same SQL as the Loco side: SQLite rounds a binary double, PostgreSQL an exact numeric.
  Order.where("unit_price * discount < total").order(:id)
       .pluck(:id, Arel.sql("round(unit_price * discount, 4)")).map { |id, r| [id, dec(r, 4)] }
end

STEPS["M22"] = lambda do
  ls = Listing.where("id <= 9").to_a
  dec(ls.sum(&:weight) / ls.size, 6)
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
