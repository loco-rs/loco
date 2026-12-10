# Warehouse, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [W01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"

NOW = 1_772_809_200

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, pool: 40, timeout_ms: 5000)

module FrozenNow
  def current_time_from_proper_timezone
    Time.at(NOW).utc
  end
end
ActiveRecord::Base.singleton_class.prepend(FrozenNow)

module AlwaysFraction
  def quoted_date(value)
    out = super
    value.respond_to?(:usec) && out !~ /\.\d+\z/ ? "#{out}.000000" : out
  end
end
ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(AlwaysFraction) if DIALECT == :sqlite

class Warehouse < ActiveRecord::Base; end
class Item < ActiveRecord::Base; end
class StockLevel < ActiveRecord::Base; end
class StockMove < ActiveRecord::Base; end
class Reservation < ActiveRecord::Base; end
class BomLine < ActiveRecord::Base; end

STEPS = {}

# ---- helpers --------------------------------------------------------------------------------
def busy?(e)
  (defined?(SQLite3::BusyException) && e.is_a?(SQLite3::BusyException)) ||
    e.is_a?(ActiveRecord::LockWaitTimeout) || (e.cause && busy?(e.cause))
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::Deadlocked then "deadlock"
  when ActiveRecord::SerializationFailure then "serialization_failure"
  else
    if busy?(e) then "busy"
    elsif e.message =~ /CHECK constraint/ then "check_violation"
    else raise e
    end
  end
end

# Run a block in a transaction; nil on success, the label on a database error.
def attempt
  ActiveRecord::Base.transaction { yield }
  nil
rescue ActiveRecord::ActiveRecordError, SQLite3::Exception => e
  label(e)
end

def wh(code) = Warehouse.find_by!(code: code)
def item(sku) = Item.find_by!(sku: sku)
def lvl(w, sku) = StockLevel.find_by!(warehouse_id: wh(w).id, item_id: item(sku).id)

def level_json(l) = { on_hand: l.on_hand, reserved: l.reserved, lock_version: l.lock_version }
def moves_of(l) = StockMove.where(warehouse_id: l.warehouse_id, item_id: l.item_id).count

def mv(l, delta, kind, ref)
  StockMove.create!(warehouse_id: l.warehouse_id, item_id: l.item_id, delta: delta, kind: kind, reference: ref)
end

def skus = Item.pluck(:id, :sku).to_h

class Gate
  def initialize(n)
    @n = n
    @c = 0
    @m = Mutex.new
    @cv = ConditionVariable.new
  end

  def wait
    @m.synchronize do
      @c += 1
      if @c >= @n
        @cv.broadcast
      else
        @cv.wait(@m) while @c < @n
      end
    end
  end
end

RETRYABLE = %w[busy deadlock serialization_failure lock_timeout].freeze

def money(d) = format("%.2f", d)

# ---- W01-W03 --------------------------------------------------------------------------------
STEPS["W01"] = lambda do
  l = lvl("EAST", "TUBES")
  err = attempt do
    StockLevel.update_counters(l.id, on_hand: 7)
    mv(l, 7, "receipt", "PO-1")
  end
  return { error: err } if err

  { level: level_json(StockLevel.find(l.id)), moves: moves_of(l) }
end

STEPS["W02"] = lambda do
  src = lvl("EAST", "SPOKE")
  dst = lvl("WEST", "SPOKE")
  err = attempt do
    StockLevel.update_counters(src.id, on_hand: -100)
    StockLevel.update_counters(dst.id, on_hand: 100)
    mv(src, -100, "transfer_out", "TR-1")
    mv(dst, 100, "transfer_in", "TR-1")
  end
  return { error: err } if err

  {
    src: level_json(StockLevel.find(src.id)),
    dst: level_json(StockLevel.find(dst.id)),
    net: StockMove.where(reference: "TR-1").sum(:delta)
  }
end

STEPS["W03"] = lambda do
  l = lvl("EAST", "SEAT")
  err = attempt do
    mv(l, -20, "issue", "SO-X")
    StockLevel.update_counters(l.id, on_hand: -20)
  end
  { result: err, on_hand: StockLevel.find(l.id).on_hand, moves: moves_of(l) }
end

# ---- W04-W06 concurrency --------------------------------------------------------------------
def run_racers(jobs)
  gate = Gate.new(jobs.size)
  threads = jobs.each_with_index.map do |job, n|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        gate.wait
        tries = 0
        begin
          job.call(n)
        rescue StandardError => e
          lb = (label(e) rescue "error")
          if RETRYABLE.include?(lb) && tries < 8
            tries += 1
            retry
          end
          "error"
        end
      end
    end
  end
  threads.map(&:value)
end

STEPS["W04"] = lambda do
  l = lvl("EAST", "SEAT")
  job = lambda do |n|
    ActiveRecord::Base.transaction do
      won = StockLevel.where(id: l.id).where("on_hand >= 1").update_all(on_hand: Arel.sql("on_hand - 1"))
      mv(l, -1, "issue", "race-#{n}") if won == 1
      won == 1 ? "won" : "lost"
    end
  end
  outs = run_racers(Array.new(20) { job })
  won = outs.count("won")
  lost = outs.count("lost")
  issued = StockMove.where("reference LIKE 'race-%'").sum(:delta)
  out = { won: won, lost: lost, errors: outs.size - won - lost, on_hand: StockLevel.find(l.id).on_hand, issued: issued }
  StockMove.where("reference LIKE 'race-%'").delete_all
  out
end

STEPS["W05"] = lambda do
  l = lvl("EAST", "TYRE")
  job = lambda do |n|
    ActiveRecord::Base.transaction do
      cur = StockLevel.lock.find(l.id)
      next "out_of_stock" if cur.on_hand - cur.reserved < 3

      Reservation.create!(warehouse_id: l.warehouse_id, item_id: l.item_id, qty: 3, status: "active", order_ref: "race-#{n}")
      cur.update!(reserved: cur.reserved + 3)
      "reserved"
    end
  end
  outs = run_racers(Array.new(10) { job }).sort
  after = StockLevel.find(l.id)
  active = Reservation.where(warehouse_id: l.warehouse_id, item_id: l.item_id, status: "active").sum(:qty)
  out = { outcomes: outs, reserved: after.reserved, active_qty: active }
  Reservation.where("order_ref LIKE 'race-%'").delete_all
  after.update!(reserved: 6)
  out
end

STEPS["W06"] = lambda do
  a = lvl("WEST", "BOLT")
  b = StockLevel.find(a.id)
  res = lambda do |obj, by|
    obj.update!(on_hand: obj.on_hand + by)
    { "Ok" => level_json(obj) }
  rescue StandardError => e
    { "Err" => label(e) }
  end
  { first: res.call(a, 1), second: res.call(b, 2) }
end

# ---- W07-W09 BOM ----------------------------------------------------------------------------
def explode(sku)
  totals = Hash.new(0)
  stack = [[item(sku).id, 1]]
  until stack.empty?
    id, m = stack.pop
    BomLine.where(parent_id: id).each do |b|
      q = m * b.qty_per
      totals[b.component_id] += q
      stack << [b.component_id, q]
    end
  end
  names = skus
  totals.map { |i, q| [names[i], q] }.sort
end

STEPS["W07"] = -> { { bike: explode("BIKE"), trike: explode("TRIKE"), wheel: explode("WHEEL"), bolt: explode("BOLT") } }

def reaches?(from, to)
  seen = {}
  queue = [from]
  until queue.empty?
    cur = queue.shift
    BomLine.where(parent_id: cur).pluck(:component_id).each do |c|
      next if seen[c]

      seen[c] = true
      queue << c
    end
  end
  seen.key?(to)
end

STEPS["W08"] = lambda do
  id = ->(s) { item(s).id }
  edges = [%w[RIM BIKE], %w[BELL RIM], %w[BOLT WHEEL], %w[WHEEL BIKE], %w[BIKE ALLOY]].map do |p, c|
    { edge: "#{p}>#{c}", cycle: reaches?(id.(c), id.(p)) }
  end
  self_edge = attempt { BomLine.create!(parent_id: id.("BOLT"), component_id: id.("BOLT"), qty_per: 1) }
  { edges: edges, self: self_edge }
end

STEPS["W09"] = lambda do
  out = {}
  names = skus
  %w[EAST WEST SOUTH].each do |w|
    levels = StockLevel.where(warehouse_id: wh(w).id).to_h { |l| [l.item_id, l.on_hand - l.reserved] }
    per = {}
    %w[BIKE TRIKE WHEEL FRAME].each do |p|
      pid = item(p).id
      can = BomLine.where(parent_id: pid).map { |b| (levels[b.component_id] || 0) / b.qty_per }.min
      per[names[pid]] = can
    end
    out[w] = per
  end
  out
end

# ---- W10-W12 aggregates ---------------------------------------------------------------------
STEPS["W10"] = lambda do
  rows = StockLevel.joins("JOIN warehouses w ON w.id = stock_levels.warehouse_id JOIN items i ON i.id = stock_levels.item_id")
                   .pluck(Arel.sql("w.code, i.unit_cost, stock_levels.on_hand"))
  by = Hash.new { |h, k| h[k] = [BigDecimal("0"), 0] }
  rows.each do |code, cost, q|
    by[code][0] += BigDecimal(cost.to_s) * q
    by[code][1] += q
  end
  by.keys.sort.map { |c| { code: c, value: money(by[c][0]), units: by[c][1] } }
end

STEPS["W11"] = lambda do
  names = skus
  StockLevel.group(:item_id).having("SUM(on_hand) < 60").order(Arel.sql("SUM(on_hand), item_id"))
            .pluck(:item_id, Arel.sql("SUM(on_hand)"), Arel.sql("COUNT(*)"))
            .map { |i, q, n| [names[i], q, n] }
end

STEPS["W12"] = lambda do
  l = lvl("SOUTH", "BELL")
  n = m = nil
  err = attempt do
    n = StockMove.insert_all((1..5).map { |k| { warehouse_id: l.warehouse_id, item_id: l.item_id, delta: k, kind: "adjust", reference: "bulk-#{k}", created_at: Time.at(NOW).utc } }).length
    north = wh("NORTH")
    m = StockLevel.insert_all([
      { warehouse_id: l.warehouse_id, item_id: l.item_id, on_hand: 0, reserved: 0, created_at: Time.at(NOW).utc, updated_at: Time.at(NOW).utc },
      { warehouse_id: north.id, item_id: l.item_id, on_hand: 0, reserved: 0, created_at: Time.at(NOW).utc, updated_at: Time.at(NOW).utc }
    ]).length
  end
  return { error: err } if err

  { moves: n, levels: m, net: StockMove.where("reference LIKE 'bulk-%'").sum(:delta) }
end

# ---- W13-W16 constraints and bulk writes ----------------------------------------------------
STEPS["W13"] = lambda do
  l = lvl("EAST", "TYRE")
  {
    dup_sku: attempt { Item.create!(sku: "BIKE", name: "Dup", unit_cost: BigDecimal("1.00"), active: true) },
    missing_item: attempt { StockLevel.create!(warehouse_id: l.warehouse_id, item_id: 9999, on_hand: 0, reserved: 0) },
    reserved_over_on_hand: attempt { StockLevel.find(l.id).update!(reserved: l.on_hand + 1) },
    zero_qty: attempt { Reservation.create!(warehouse_id: l.warehouse_id, item_id: l.item_id, qty: 0, status: "active") },
    bad_kind: attempt { StockMove.create!(warehouse_id: l.warehouse_id, item_id: l.item_id, delta: 1, kind: "theft") },
    zero_delta: attempt { StockMove.create!(warehouse_id: l.warehouse_id, item_id: l.item_id, delta: 0, kind: "adjust") }
  }
end

def okerr(label_, n) = label_ ? { "Err" => label_ } : { "Ok" => n }

STEPS["W14"] = lambda do
  empty = wh("NORTH")
  east = wh("EAST")
  n1 = 0
  e1 = attempt do
    it = Item.find_by!(sku: "BELL")
    StockLevel.create!(warehouse_id: empty.id, item_id: it.id, on_hand: 0, reserved: 0)
    n1 = Warehouse.where(id: empty.id).delete_all
  end
  n2 = 0
  e2 = attempt { n2 = Warehouse.where(id: east.id).delete_all }
  {
    empty: okerr(e1, n1),
    east: okerr(e2, n2),
    levels_left: StockLevel.where(warehouse_id: empty.id).count,
    warehouses: Warehouse.count
  }
end

STEPS["W15"] = lambda do
  l = lvl("EAST", "TYRE")
  n = qty = 0
  err = attempt do
    rs = Reservation.where(warehouse_id: l.warehouse_id, item_id: l.item_id, status: "active")
    qty = rs.sum(:qty)
    n = rs.update_all(status: "released")
    StockLevel.where(id: l.id).update_all(reserved: Arel.sql("reserved - #{qty}"))
  end
  return { error: err } if err

  { released: n, qty: qty, level: level_json(StockLevel.find(l.id)) }
end

STEPS["W16"] = lambda do
  wid = wh("WEST").id
  n = StockLevel.where(warehouse_id: wid).order(:on_hand, :id).limit(3).update_all(on_hand: Arel.sql("on_hand + 10"))
  low = StockLevel.where(warehouse_id: wid).order(:on_hand, :id).limit(5).pluck(:item_id, :on_hand)
  { updated: n, lowest: low }
end

# ---- W17-W20 --------------------------------------------------------------------------------
STEPS["W17"] = lambda do
  l = lvl("EAST", "SPOKE")
  ActiveRecord::Base.transaction do
    [-30, 50, -5, -200, 10].each_with_index { |d, k| mv(l, d, "adjust", "win-#{k}") }
  end
  run = 0
  StockMove.where(warehouse_id: l.warehouse_id, item_id: l.item_id).where("reference LIKE 'win-%'")
           .order(:reference).pluck(:reference, :delta).map { |r, d| run += d; [r, d, run] }
end

STEPS["W18"] = lambda do
  a = lvl("WEST", "TYRE")
  b = lvl("SOUTH", "TYRE")
  inner = nil
  err = attempt do
    a.update!(on_hand: a.on_hand + 1)
    begin
      ActiveRecord::Base.transaction(requires_new: true) do
        b.update!(on_hand: b.on_hand + 1)
        b.update!(reserved: b.on_hand + 100)
      end
    rescue ActiveRecord::ActiveRecordError => e
      inner = label(e)
    end
  end
  {
    out: err ? { error: err } : { inner: inner },
    west: StockLevel.find(a.id).on_hand,
    south: StockLevel.find(b.id).on_hand
  }
end

STEPS["W19"] = lambda do
  {
    refs: Reservation.order(Arel.sql("order_ref ASC NULLS LAST, id")).pluck(:order_ref),
    distinct_items: StockMove.group(:warehouse_id).order(:warehouse_id).distinct.count(:item_id).to_a,
    fulfilled: Reservation.where(status: "fulfilled").exists?,
    inactive: Item.where(active: false).pluck(:sku)
  }
end

STEPS["W20"] = lambda do
  a = lvl("EAST", "BOLT")
  b = lvl("WEST", "BOLT")
  ids = [a.id, b.id].sort
  mover = lambda do |src, dst, n|
    lambda do |_|
      ActiveRecord::Base.transaction do
        ids.each { |i| StockLevel.lock.find(i) }
        StockLevel.where(id: src.id).update_all(on_hand: Arel.sql("on_hand - #{n}"))
        StockLevel.where(id: dst.id).update_all(on_hand: Arel.sql("on_hand + #{n}"))
      end
      "ok"
    end
  end
  jobs = [mover.call(a, b, 4), mover.call(b, a, 9)]
  gate = Gate.new(2)
  outs = jobs.map do |j|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        gate.wait
        tries = 0
        begin
          j.call(0)
        rescue StandardError => e
          lb = (label(e) rescue "error")
          if RETRYABLE.include?(lb) && tries < 8
            tries += 1
            retry
          end
          lb
        end
      end
    end
  end.map(&:value)
  e = StockLevel.find(a.id).on_hand
  w = StockLevel.find(b.id).on_hand
  { outcomes: outs, east: e, west: w, total: e + w }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
