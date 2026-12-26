# Warehouse, ActiveRecord side (KPI 16 workload). Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Warehouse < ActiveRecord::Base
  has_many :stock_levels
end
class Product < ActiveRecord::Base
  has_many :stock_levels
end
class StockLevel < ActiveRecord::Base
  self.primary_key = %i[warehouse_id product_id]
  belongs_to :warehouse
  belongs_to :product
end
class Transfer < ActiveRecord::Base
  has_many :lines, class_name: "TransferLine"
end
class TransferLine < ActiveRecord::Base; end
class StockMove < ActiveRecord::Base; end
class Reservation < ActiveRecord::Base; end

def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def level(w, p) = StockLevel.where(warehouse_id: w, product_id: p)

# Receive qty of p into w: upsert with an expression, log the move.
def receive(w, p, qty)
  conn = ActiveRecord::Base.connection
  conn.execute("INSERT INTO stock_levels (warehouse_id, product_id, on_hand, reserved, lock_version) " \
               "VALUES (#{w}, #{p}, #{qty}, 0, 0) ON CONFLICT (warehouse_id, product_id) " \
               "DO UPDATE SET on_hand = stock_levels.on_hand + excluded.on_hand")
  StockMove.create!(warehouse_id: w, product_id: p, kind: "receipt", qty: qty, reason: nil, moved_at: NOW, transfer_id: nil)
end

def bump(rel, col, delta)
  rel.update_all(col.to_sym => Arel.sql("#{col} + (#{delta})"))
end

STEPS = {}

STEPS["W01"] = lambda do
  StockLevel.joins(:warehouse).group("warehouses.id").order("warehouses.id")
            .pluck("warehouses.id", Arel.sql("SUM(on_hand)"), Arel.sql("SUM(reserved)"))
            .map { |w, o, r| { wh: w, on_hand: o, reserved: r } }
end

STEPS["W02"] = lambda do
  StockLevel.joins(:warehouse, :product).group("warehouses.id").order("warehouses.id")
            .pluck("warehouses.id", Arel.sql("SUM(products.unit_cost * stock_levels.on_hand)"))
            .map { |w, v| { wh: w, value: v && dec(v, 2) } }
end

STEPS["W03"] = lambda do
  ok = begin
    ActiveRecord::Base.transaction do
      receive(2, 2, 10)
      receive(1, 2, 5)
    end
    true
  rescue StandardError
    false
  end
  rows = StockLevel.where(warehouse_id: 2, product_id: 2).or(StockLevel.where(warehouse_id: 1, product_id: 2))
                   .order(:warehouse_id, :product_id)
  { ok: ok, moves: StockMove.count,
    levels: rows.map { |l| [ l.warehouse_id, l.product_id, l.on_hand, l.reserved ] } }
end

STEPS["W04"] = lambda do
  before = StockMove.count
  err = begin
    ActiveRecord::Base.transaction do
      StockMove.create!(warehouse_id: 1, product_id: 1, kind: "issue", qty: -100, reason: "oversell", moved_at: NOW, transfer_id: nil)
      bump(level(1, 1), "on_hand", -100)
    end
    nil
  rescue StandardError => e
    label(e)
  end
  { err: err, moves: [ before, StockMove.count ], on_hand: level(1, 1).first.on_hand }
end

STEPS["W05"] = lambda do
  reserve = lambda do |order, w, p, qty|
    ActiveRecord::Base.transaction do
      l = level(w, p).first
      next "conflict" if l.on_hand - l.reserved < qty
      r = Reservation.create!(order_ref: order, product_id: p, warehouse_id: w, qty: qty,
                              status: "active", created_at: NOW, expires_at: NOW + 2.days)
      bump(level(w, p), "reserved", qty)
      r.id
    end
  rescue StandardError => e
    label(e)
  end
  a = reserve.call("SO-0100", 1, 1, 5)
  b = reserve.call("SO-0101", 1, 1, 1000)
  c = reserve.call("SO-0100", 1, 2, 1)
  l = level(1, 1).first
  { first: a.is_a?(Integer) ? { Ok: a } : { Err: a }, second: b.is_a?(Integer) ? { Ok: b } : { Err: b },
    dup_ref: c.is_a?(Integer) ? { Ok: c } : { Err: c }, reserved: l.reserved, on_hand: l.on_hand }
end

STEPS["W06"] = lambda do
  refs = []
  ActiveRecord::Base.transaction do
    Reservation.where(status: "active").where("expires_at < ?", NOW).order(:id).each do |r|
      bump(level(r.warehouse_id, r.product_id), "reserved", -r.qty)
      refs << r.order_ref
      r.update!(status: "released")
    end
  end
  { released: refs, reserved_total: StockLevel.sum(:reserved), active: Reservation.where(status: "active").count }
end

STEPS["W07"] = lambda do
  ok = begin
    ActiveRecord::Base.transaction do
      t = Transfer.find(3)
      TransferLine.where(transfer_id: t.id).order(:id).each do |l|
        bump(level(t.from_wh_id, l.product_id), "on_hand", -l.qty)
        StockMove.create!(warehouse_id: t.from_wh_id, product_id: l.product_id, kind: "transfer_out",
                          qty: -l.qty, reason: nil, moved_at: NOW, transfer_id: t.id)
      end
      t.update!(status: "in_transit")
      t = Transfer.find(2)
      TransferLine.where(transfer_id: t.id).order(:id).each { |l| receive(t.to_wh_id, l.product_id, l.qty) }
      t.update!(status: "received", received_at: NOW)
    end
    true
  rescue StandardError
    false
  end
  { ok: ok,
    transfers: Transfer.order(:id).map { |t| [ t.id, t.status, !t.received_at.nil? ] },
    on_hand_total: StockLevel.sum(:on_hand) }
end

STEPS["W08"] = lambda do
  before = StockLevel.sum(:on_hand)
  err = begin
    ActiveRecord::Base.transaction do
      [ [ 1, 2 ], [ 2, 10_000 ] ].each { |p, q| bump(level(1, p), "on_hand", -q) }
    end
    nil
  rescue StandardError => e
    label(e)
  end
  { err: err, before: before, after: StockLevel.sum(:on_hand) }
end

STEPS["W10"] = lambda do
  StockMove.group(:kind).order(:kind)
           .pluck(:kind, Arel.sql("COUNT(*)"), Arel.sql("SUM(qty)"), Arel.sql("SUM(ABS(qty))"))
           .map { |k, n, net, vol| { kind: k, n: n, net: net, volume: vol } }
end

STEPS["W11"] = lambda do
  StockMove.where(warehouse_id: 1).order(:product_id, :id)
           .pluck(:id, :product_id, :qty,
                  Arel.sql("SUM(qty) OVER (PARTITION BY product_id ORDER BY id)"),
                  Arel.sql("RANK() OVER (PARTITION BY product_id ORDER BY qty DESC)"))
end

STEPS["W12"] = lambda do
  StockLevel.joins(:product).group("products.id").having("SUM(stock_levels.on_hand) < products.reorder_point")
            .order("products.sku")
            .pluck("products.sku", Arel.sql("SUM(stock_levels.on_hand)"), "products.reorder_point")
            .map { |s, t, r| { sku: s, total: t, reorder_point: r } }
end

STEPS["W09"] = lambda do
  bump(level(1, 1), "on_hand", 1)
  bump(level(3, 3), "on_hand", -2)
  StockLevel.where("CAST(stock_levels.on_hand AS BIGINT) <> (SELECT CAST(SUM(m.qty) AS BIGINT) FROM stock_moves m " \
                   "WHERE m.warehouse_id = stock_levels.warehouse_id AND m.product_id = stock_levels.product_id)")
            .order(:warehouse_id, :product_id).map { |l| [ l.warehouse_id, l.product_id, l.on_hand ] }
end

STEPS["W13"] = lambda do
  Transfer.create!(from_wh_id: 3, to_wh_id: 1, status: "draft", created_at: NOW, received_at: nil)
  counts = Transfer.left_joins(:lines).group("transfers.id").order("transfers.id")
                   .pluck("transfers.id", Arel.sql("COUNT(transfer_lines.id)"))
  empty = Transfer.where.missing(:lines).order(:id).pluck(:id)
  { counts: counts, empty: empty }
end

STEPS["W15"] = lambda do
  StockMove.where("(moved_at, id) > (?, ?)", NOW, 20).order(:moved_at, :id).limit(3).pluck(:id)
end

STEPS["W16"] = lambda do
  sizes = []
  net = 0
  StockMove.find_in_batches(batch_size: 7) do |b|
    sizes << b.size
    net += b.sum(&:qty)
  end
  { sizes: sizes, net: net }
end

STEPS["W17"] = lambda do
  a = Product.find(1)
  b = Product.find(1)
  a.update!(reorder_point: 99)
  lost = begin
    b.update!(perishable: true)
    nil
  rescue StandardError => e
    label(e)
  end
  p = Product.find(1)
  { lost: lost, reorder_point: p.reorder_point, perishable: p.perishable, version: p.lock_version }
end

STEPS["W18"] = lambda do
  tr = lambda do |&blk|
    ActiveRecord::Base.transaction(requires_new: true) { blk.call }
    nil
  rescue StandardError => e
    label(e)
  end
  {
    dup: tr.call { TransferLine.create!(transfer_id: 1, product_id: 1, qty: 1) },
    fk: tr.call { TransferLine.create!(transfer_id: 1, product_id: 999, qty: 1) },
    zero: tr.call { TransferLine.create!(transfer_id: 1, product_id: 7, qty: 0) },
    code: tr.call { Warehouse.create!(code: "EAST", name: "again", region: "x") },
    selfmove: tr.call { Transfer.create!(from_wh_id: 1, to_wh_id: 1, status: "draft", created_at: NOW, received_at: nil) },
    badkind: tr.call { StockMove.create!(warehouse_id: 1, product_id: 1, kind: "teleport", qty: 1, reason: nil, moved_at: NOW, transfer_id: nil) }
  }
end

STEPS["W19"] = lambda do
  lines = TransferLine.where(transfer_id: Transfer.where(status: "draft").select(:id)).delete_all
  res = Reservation.where.not(status: "active").delete_all
  { lines: lines, reservations: res, lines_left: TransferLine.count }
end

STEPS["W20"] = lambda do
  rows = (1..4).map do |p|
    { warehouse_id: 1, product_id: p, kind: "adjust", qty: p * 3, reason: "cycle count", moved_at: NOW, transfer_id: nil }
  end
  n = StockMove.insert_all(rows).length
  { inserted: n, net: StockMove.where(kind: "adjust").sum(:qty) }
end

STEPS["W21"] = lambda do
  under = Reservation.where("order_ref LIKE ? ESCAPE '\\'", "SO\\_%").order(:order_ref).pluck(:order_ref)
  pct = Reservation.where("order_ref LIKE ? ESCAPE '\\'", "%\\%").pluck(:order_ref)
  ci = Reservation.where("LOWER(order_ref) LIKE LOWER(?)", "so-000%").count
  { under: under, pct: pct, ci: ci }
end

STEPS["W22"] = lambda do
  Reservation.group(Arel.sql("DATE(expires_at)")).order(Arel.sql("DATE(expires_at)"))
             .pluck(Arel.sql("DATE(expires_at)"), Arel.sql("COUNT(*)")).map { |d, n| [ d.to_s, n ] }
end

STEPS["W23"] = lambda do
  StockMove.group(:warehouse_id).order(:warehouse_id)
           .pluck(:warehouse_id, Arel.sql("SUM(CASE WHEN qty > 0 THEN qty ELSE 0 END)"),
                  Arel.sql("SUM(CASE WHEN qty < 0 THEN qty ELSE 0 END)"))
end

STEPS["W24"] = lambda do
  Warehouse.order(:id).includes(:stock_levels).map { |w| [ w.code, w.stock_levels.map(&:product_id).sort ] }
end

STEPS["W25"] = lambda do
  rows = StockMove.group(:warehouse_id).order(:warehouse_id).pluck(:warehouse_id, Arel.sql("COUNT(DISTINCT product_id)"))
  { distinct: rows, issued_from_3: StockMove.where(warehouse_id: 3, kind: "issue").exists? }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
