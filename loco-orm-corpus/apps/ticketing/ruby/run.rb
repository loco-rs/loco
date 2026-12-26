# Ticketing, ActiveRecord side (KPI 16 round 2 workload). Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Venue < ActiveRecord::Base; end
class Section < ActiveRecord::Base; end
class Event < ActiveRecord::Base
  has_many :seats
  has_many :orders
  has_many :tickets, through: :orders
  has_many :notes, as: :noteable
end
class Seat < ActiveRecord::Base; end
class Customer < ActiveRecord::Base
  has_many :orders
  has_many :tickets, through: :orders
  has_many :notes, as: :noteable
end
class Order < ActiveRecord::Base
  belongs_to :customer
  belongs_to :event
  has_many :tickets
  has_many :notes, as: :noteable
end
class Ticket < ActiveRecord::Base; end
class Note < ActiveRecord::Base
  belongs_to :noteable, polymorphic: true
end
class SectionStat < ActiveRecord::Base
  self.table_name = "section_stats"
end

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
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def busy?(e)
  (defined?(SQLite3::BusyException) && e.is_a?(SQLite3::BusyException)) || e.is_a?(ActiveRecord::LockWaitTimeout) ||
    e.is_a?(ActiveRecord::Deadlocked) || e.is_a?(ActiveRecord::SerializationFailure) || (e.cause && busy?(e.cause))
end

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

# Run the block in `n` threads released together; each retries a busy database up to 40 times.
def race(n)
  gate = Gate.new(n)
  threads = Array.new(n) do |i|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        yield(i, gate)
      end
    end
  end
  threads.map(&:value)
end

def retrying
  tries = 0
  begin
    yield
  rescue StandardError => e
    raise unless busy?(e) && tries < 40

    tries += 1
    sleep 0.015
    retry
  end
end

STEPS = {}

STEPS["T01"] = lambda do
  Seat.group(:event_id, :status).order(:event_id, :status).count.map { |(e, s), n| [e, s, n] }
end

STEPS["T02"] = lambda do
  w = "PARTITION BY section_id ORDER BY price DESC"
  Seat.where(event_id: 1, status: "open")
      .select("seats.id, section_id, price, RANK() OVER (#{w}) AS r, DENSE_RANK() OVER (#{w}) AS d")
      .order("section_id, price DESC, id").map { |s| [s.id, s.section_id, dec(s.price, 2), s.r, s.d] }
end

STEPS["T03"] = lambda do
  Order.select("id, total, SUM(total) OVER (ORDER BY id) AS run, LAG(total) OVER (ORDER BY id) AS prev")
       .order(:id).map { |o| [o.id, dec(o.total, 2), o.run && dec(o.run, 2), o.prev && dec(o.prev, 2)] }
end

STEPS["T04"] = lambda do
  rows = Order.joins(:customer).group("customers.name").having("COUNT(*) >= 1").order("customers.name")
              .pluck(Arel.sql("customers.name"), Arel.sql("SUM(orders.total)"), Arel.sql("COUNT(*)"))
  { by_customer: rows.map { |n, s, c| [n, s && dec(s, 2), c] }, avg: dec(Order.average(:total), 2) }
end

STEPS["T05"] = lambda do
  Note.create!(noteable: Event.find(2), body: "Sound check at 5")
  Note.create!(noteable: Customer.find(1), body: "VIP")
  loaded = Note.includes(:noteable).order(:id).to_a
  names = loaded.map do |n|
    t = case n.noteable
        when Event then "event:#{n.noteable.title}"
        when Customer then "customer:#{n.noteable.name}"
        when Order then "order:#{n.noteable.id}"
        end
    [n.body, t]
  end
  { event_notes: Note.where(noteable_type: "Event").count,
    cust2: Note.where(noteable_type: "Customer", noteable_id: 2).order(:id).pluck(:body),
    loaded: names, first: [loaded[0].noteable_type, loaded[0].noteable_id] }
end

STEPS["T06"] = lambda do
  { event: Event.find(1).notes.order(:id).pluck(:body),
    customer: Customer.find(1).notes.order(:id).pluck(:body),
    order: Order.find(1).notes.order(:id).pluck(:body),
    with_vip_note: Customer.where(id: Note.where(noteable_type: "Customer", body: "VIP").select(:noteable_id)).order(:id).pluck(:name) }
end

STEPS["T07"] = lambda do
  { ann_seats: Customer.find(1).tickets.order("tickets.id").pluck(:seat_id),
    event1_tickets: Event.find(1).tickets.order("tickets.id").pluck("tickets.id"),
    buyers: Customer.joins(:tickets).group("customers.name").order("customers.name").pluck(Arel.sql("customers.name"), Arel.sql("COUNT(*)")),
    per_event: Event.includes(:tickets).order(:id).map { |e| e.tickets.size },
    big_orders: Event.where(id: Order.where("total > 100").select(:event_id)).order(:id).pluck(:title) }
end

STEPS["T08"] = lambda do
  ev = Event.find(3)
  before = ev.meta
  ev.update!(meta: { age: 18, doors: "21:00", tags: %w[club late] })
  again = Event.find(3)
  bob = Customer.find(2)
  was_none = bob.prefs.nil?
  bob.update!(prefs: { news: true, seat: "back" })
  ann = Customer.find(1)
  ann.update!(prefs: nil)
  { before: [before["age"], before["doors"], before["tags"]], after: again.meta["tags"], lock: [ev.lock_version, again.lock_version],
    bob_was_none: was_none, bob: bob.prefs["seat"], ann_none: ann.prefs.nil? }
end

BUMP = Arel.sql("views = section_stats.views + excluded.views")

STEPS["T09"] = lambda do
  up = ->(e, s, v) { SectionStat.upsert({ event_id: e, section_id: s, views: v }, unique_by: %i[event_id section_id], on_duplicate: BUMP) }
  up.call(1, 1, 5)
  up.call(1, 1, 2)
  SectionStat.insert_all([{ event_id: 1, section_id: 1, views: 99 }], unique_by: %i[event_id section_id])
  # equal keys collapse into the last row, in order of first appearance
  SectionStat.upsert_all([{ event_id: 1, section_id: 3, views: 1 }, { event_id: 1, section_id: 2, views: 7 }],
                         unique_by: %i[event_id section_id], update_only: :views)
  Customer.upsert({ email: "ann@example.com", name: "Ann Renamed", prefs: nil }, unique_by: :email, update_only: :name)
  { stats: SectionStat.order(:event_id, :section_id).map { |s| [s.event_id, s.section_id, s.views] },
    ann: Customer.find(1).name, customers: Customer.count }
end

def claim(order_id, seat)
  n = Seat.where(id: seat, status: "open").update_all(status: "sold")
  raise ActiveRecord::RecordNotFound if n.zero?

  s = Seat.find(seat)
  Ticket.create!(order_id: order_id, seat_id: s.id, price: s.price)
  s.price
end

STEPS["T10"] = lambda do
  result = ActiveRecord::Base.transaction do
    order = Order.create!(customer_id: 3, event_id: 1, placed_at: Time.current, total: 0)
    got = []
    total = BigDecimal("0")
    [3, 1, 4].each do |seat|
      begin
        p = ActiveRecord::Base.transaction(requires_new: true) { claim(order.id, seat) }
        total += p
        got << [seat, "ok"]
      rescue StandardError => e
        got << [seat, label(e)]
      end
    end
    dup = begin
      ActiveRecord::Base.transaction(requires_new: true) { Ticket.create!(order_id: order.id, seat_id: 2, price: 1) }
      nil
    rescue StandardError => e
      label(e)
    end
    got << ["dup", dup]
    Order.where(id: order.id).update_all(total: total)
    Event.where(id: 1).update_all(sold_count: Arel.sql("sold_count + 2"))
    { steps: got, total: dec(total, 2) }
  end
  { result: result, seats: Seat.where(id: [1, 3, 4]).order(:id).pluck(:status), tickets: Ticket.count }
end

STEPS["T11"] = lambda do
  out = race(8) do |_i, gate|
    gate.wait
    retrying do
      ActiveRecord::Base.transaction do
        n = Seat.where(id: 35, status: "open").update_all(status: "sold")
        raise ActiveRecord::RecordNotFound if n.zero?

        s = Seat.find(35)
        o = Order.create!(customer_id: 5, event_id: 2, placed_at: Time.current, total: s.price)
        Ticket.create!(order_id: o.id, seat_id: s.id, price: s.price)
        Event.where(id: 2).update_all(sold_count: Arel.sql("sold_count + 1"))
      end
      "sold"
    rescue ActiveRecord::RecordNotFound
      "taken"
    end
  end
  { outcomes: out.sort, tickets: Ticket.where(seat_id: 35).count }
end

STEPS["T12"] = lambda do
  out = race(2) do |_i, gate|
    ev = Event.find(2)
    gate.wait
    retrying do
      ev.update!(title: "Jazz Evening (moved)")
      "ok"
    rescue ActiveRecord::StaleObjectError
      "stale"
    end
  end
  ev = Event.find(2)
  { outcomes: out.sort, title: ev.title, lock: ev.lock_version }
end

STEPS["T13"] = lambda do
  out = race(8) do |_i, gate|
    gate.wait
    retrying do
      SectionStat.upsert({ event_id: 3, section_id: 4, views: 1 }, unique_by: %i[event_id section_id], on_duplicate: BUMP)
      "ok"
    end
  end
  { outcomes: out.sort, views: SectionStat.where(event_id: 3).pluck(:views) }
end

STEPS["T14"] = lambda do
  Event.order(:id).map do |e|
    [e.id, e.sold_count, e.tickets.count, Seat.where(event_id: e.id, status: "sold").count]
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
