# Auction, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [A01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

ActiveRecord.default_timezone = :utc
path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
# SQLite timestamps are text; the corpus stores the fixed 6-digit form (CONVENTIONS section 13.3).
unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end
# Every timestamp a step writes is NOW (the Loco side runs a FixedClock).
class << Time
  def now(**) = NOW.dup
end

class User < ActiveRecord::Base
  has_many :bids, foreign_key: :bidder_id
end

class Auction < ActiveRecord::Base
  self.locking_column = :lock_version
  belongs_to :seller, class_name: "User"
  has_many :bids
  has_many :watchings
  has_many :watchers, through: :watchings, source: :user
end

class Bid < ActiveRecord::Base
  belongs_to :auction, counter_cache: :bids_count
  belongs_to :bidder, class_name: "User", counter_cache: :bids_count
end

class Watching < ActiveRecord::Base
  self.primary_key = [:auction_id, :user_id]
  belongs_to :auction, counter_cache: :watchers_count
  belongs_to :user
end

STEPS = {}

def ids(rel) = rel.map(&:id)

STEPS["A01"] = -> { { ids: ids(Auction.where(status: "open").where("ends_at > ?", NOW).order(:ends_at, :id)) } }
STEPS["A02"] = -> { { ids: ids(Auction.where(status: "open").where("ends_at <= ?", NOW).order(:id)) } }

STEPS["A03"] = lambda do
  out = []
  Auction.transaction do
    Auction.where(status: "open").where("ends_at <= ?", NOW).order(:id).each do |a|
      met = a.reserve_price_cents ? (a.current_price_cents >= a.reserve_price_cents && a.bids_count > 0) : a.bids_count > 0
      status = met ? "sold" : "unsold"
      a.update!(status: status)
      out << { id: a.id, status: status }
    end
  end
  counts = %w[open sold unsold].to_h { |s| [s, Auction.where(status: s).count] }
  { closed: out, counts: counts }
end

def place(auction, bidder, amount, locked)
  Auction.transaction do
    a = locked ? Auction.lock.find(auction) : Auction.find(auction)
    next :closed if a.status != "open" || a.ends_at <= NOW
    next :too_low if amount <= a.current_price_cents
    a.update!(current_price_cents: amount, high_bidder_id: bidder)
    Bid.create!(auction_id: auction, bidder_id: bidder, amount_cents: amount)
    :placed
  end
end

def label(&blk)
  blk.call.to_s
rescue ActiveRecord::StaleObjectError
  { error: "stale" }
end

def state(id)
  a = Auction.find(id)
  { price: a.current_price_cents, high_bidder: a.high_bidder_id, bids_count: a.bids_count,
    lock_version: a.lock_version, status: a.status }
end

STEPS["A04"] = lambda do
  before = state(7)
  r = [label { place(7, 4, 9000, false) }, label { place(7, 5, 8000, false) },
       label { place(7, 5, 9000, false) }, label { place(3, 5, 99_000, false) }]
  { before: before, results: r, after: state(7) }
end

STEPS["A05"] = lambda do
  a1 = Auction.find(8)
  a2 = Auction.find(8)
  l = lambda do |a, t|
    a.update!(title: t)
    "ok"
  rescue ActiveRecord::StaleObjectError
    { error: "stale" }
  end
  first = l.call(a1, "lot 8 (relisted)")
  second = l.call(a2, "lot 8 (other)")
  { first: first, second: second, after: state(8) }
end

STEPS["A06"] = lambda do
  a = Auction.find(9)
  before = [a.watchers.order(:id).map(&:id), a.watchers_count]
  Watching.create!(auction_id: 9, user_id: 1)
  mid = Auction.find(9).watchers_count
  Watching.find([9, 1]).destroy
  a = Auction.find(9)
  { before: before, after_add: mid, after_remove: [a.watchers.order(:id).map(&:id), a.watchers_count] }
end

STEPS["A07"] = lambda do
  Auction.update_counters(10, bids_count: 40)
  drifted = Auction.find(10).bids_count
  Auction.reset_counters(10, :bids)
  a = Auction.find(10)
  { drifted: drifted, reset: a.bids_count, real: Bid.where(auction_id: 10).count }
end

STEPS["A08"] = lambda do
  (1..4).map do |id|
    top = Bid.where(auction_id: id).order(amount_cents: :desc).first
    { auction: id, top: top && [top.bidder_id, top.amount_cents] }
  end
end

STEPS["A09"] = lambda do
  (4..8).map do |u|
    { user: u, bids: Bid.where(bidder_id: u).count, cached: User.find(u).bids_count }
  end
end

STEPS["A10"] = lambda do
  b = Bid.where(auction_id: 11).order(:id).first
  before = Auction.find(11).bids_count
  b.destroy
  { before: before, after: Auction.find(11).bids_count }
end

def race(n)
  gate = Queue.new
  threads = (0...n).map do |k|
    Thread.new do
      gate.pop
      ActiveRecord::Base.connection_pool.with_connection { yield k }
    end
  end
  n.times { gate << true }
  threads.map(&:value)
end

def retry_bid(locked, auction, bidder, amount)
  60.times do
    return place(auction, bidder, amount, locked).to_s
  rescue ActiveRecord::StaleObjectError, ActiveRecord::Deadlocked, ActiveRecord::SerializationFailure,
         ActiveRecord::LockWaitTimeout
    next
  rescue ActiveRecord::StatementInvalid => e
    next if !IS_PG && e.cause.is_a?(SQLite3::BusyException)
    raise
  rescue ActiveRecord::RecordNotUnique
    return "too_low"
  end
  "gave_up"
end

def settle(auction, results, top)
  a = Auction.find(auction)
  rows = Bid.where(auction_id: auction).count
  max = Bid.where(auction_id: auction).order(amount_cents: :desc).first
  placed = results.count("placed")
  { price_is_top: a.current_price_cents == top && max.amount_cents == top,
    high_bidder_matches: a.high_bidder_id == max.bidder_id,
    counter_matches_rows: a.bids_count == rows,
    gave_up: results.count("gave_up"),
    placed_equals_new_rows: placed == rows - (auction % 4 + 1) }
end

STEPS["R01"] = lambda do
  res = race(16) { |k| retry_bid(false, 12, 4 + (k % 5), 20_000 + 100 * k) }
  settle(12, res, 20_000 + 100 * 15)
end

STEPS["R02"] = lambda do
  res = race(16) { |k| retry_bid(true, 10, 4 + (k % 5), 30_000 + 100 * k) }
  settle(10, res, 30_000 + 100 * 15).merge(dialect: IS_PG ? "pg" : "sqlite")
end

STEPS["R03"] = lambda do
  res = race(8) do |k|
    r = "gave_up"
    30.times do
      Auction.transaction { Watching.create!(auction_id: 5, user_id: k + 1) }
      r = "watching"
      break
    rescue ActiveRecord::RecordNotUnique
      r = "already"
      break
    rescue ActiveRecord::StaleObjectError, ActiveRecord::Deadlocked, ActiveRecord::SerializationFailure,
           ActiveRecord::LockWaitTimeout
      next
    rescue ActiveRecord::StatementInvalid => e
      next if !IS_PG && e.cause.is_a?(SQLite3::BusyException)
      raise
    end
    r
  end
  a = Auction.find(5)
  rows = Watching.where(auction_id: 5).count
  { watching: res.count("watching"), already: res.count("already"), gave_up: res.count("gave_up"),
    counter_matches_rows: a.watchers_count == rows, rows: rows }
end

STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
