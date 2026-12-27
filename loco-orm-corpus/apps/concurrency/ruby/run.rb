# Concurrency (D1900), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Account < ActiveRecord::Base; end
class Setting < ActiveRecord::Base; end

def detail(e)
  case e
  when ActiveRecord::StaleObjectError then { error: "stale", model: e.record.class.name, action: e.attempted_action }
  else { error: "#{e.class}:#{e.message}" }
  end
end

def catch_error
  yield
  nil
rescue => e
  e
end

def version(id) = Account.find(id).lock_version

STEPS = {}

STEPS["C01"] = lambda do
  one = Account.find(1)
  two = Account.find(1)
  one.update!(balance: 101)
  upd = catch_error { two.update!(balance: 102) }
  touch = catch_error { two.touch }
  { update: detail(upd), touch: detail(touch), version: version(1), balance: Account.find(1).balance }
end

STEPS["C02"] = lambda do
  one = Account.find(6)
  two = Account.find(6)
  one.update!(balance: 1)
  del = catch_error { two.destroy }
  still = !Account.find_by(id: 6).nil?
  Account.find(6).destroy
  gone = Account.find_by(id: 6).nil?
  { destroy: detail(del), row_still_there: still, then_gone: gone }
end

STEPS["C03"] = lambda do
  attempts = 0
  done = nil
  loop do
    attempts += 1
    rec = Account.find(2)
    if attempts == 1
      rival = Account.find(2)
      rival.update!(balance: rival.balance + 10)
    end
    begin
      rec.update!(balance: rec.balance + 5)
      done = rec
      break
    rescue ActiveRecord::StaleObjectError
      raise if attempts >= 5
    end
  end
  { attempts: attempts, balance: done.balance, version: done.lock_version }
end

STEPS["C04"] = lambda do
  id = 3
  seen = []
  Account.find(id).update_columns(balance: 5)
  seen << ["update_columns", version(id)]
  Account.find(id).touch
  seen << ["touch", version(id)]
  Account.update_counters(id, hits: 1)
  seen << ["increment", version(id)]
  Account.where(id: id).update_all(balance: 9)
  seen << ["update_all_hash", version(id)]
  Account.where(id: id).update_all("balance = balance + 1")
  seen << ["update_all_sql", version(id)]
  Account.find(id).update!(balance: 11)
  seen << ["update", version(id)]
  seen
end

STEPS["C05"] = lambda do
  rec = Account.find(4)
  rec.lock_version = 99
  rec.balance = 1
  wrong = catch_error { rec.save! }
  after_wrong = version(4)
  ok = Account.find(4)
  ok.update!(balance: 2)
  { wrong: detail(wrong), version_after_wrong: after_wrong, ok_balance: ok.balance, ok_version: ok.lock_version }
end

STEPS["C06"] = lambda do
  work = lambda do
    10.times do
      %w[hot existing].each do |name|
        Setting.upsert({ name: name, hits: 1 }, unique_by: :name, on_duplicate: Arel.sql("hits = settings.hits + excluded.hits"))
      end
    end
  end
  Array.new(2) { Thread.new { ActiveRecord::Base.connection_pool.with_connection { work.call } } }.each(&:join)
  Setting.order(:name).map { |s| [s.name, s.hits] }
end

STEPS["C07"] = lambda do
  mem = Account.find(5)
  other = Account.find(5)
  other.update!(balance: 77)
  in_memory = mem.balance
  locked_balance = nil
  written = nil
  mem.with_lock do
    locked_balance = mem.balance
    mem.update!(balance: mem.balance + 1)
    written = mem.balance
  end
  { in_memory: in_memory, locked: locked_balance, written: written, stored: Account.find(5).balance }
end

STEPS["C08"] = lambda do
  before = Account.find(5)
  work = lambda do
    10.times do
      row = Account.find(5)
      row.with_lock { row.update!(balance: row.balance + 1) }
    end
  end
  Array.new(2) { Thread.new { ActiveRecord::Base.connection_pool.with_connection { work.call } } }.each(&:join)
  after = Account.find(5)
  { added: after.balance - before.balance, versions: after.lock_version - before.lock_version }
end

STEPS["C09"] = lambda do
  return { advisory: "unsupported" } if DIALECT == :sqlite

  pool = ActiveRecord::Base.connection_pool
  a = pool.checkout
  b = pool.checkout
  try = ->(c) { c.select_value("SELECT pg_try_advisory_lock(42)") }
  rel = ->(c) { c.select_value("SELECT pg_advisory_unlock(42)") }
  a_takes = try.(a)
  b_refused = try.(b)
  log = Queue.new
  waiter = Thread.new { b.execute("SELECT pg_advisory_lock(42)"); log << "b_acquired" }
  sleep 0.2
  log << "a_released"
  rel.(a)
  waiter.join
  order = Array.new(log.size) { log.pop }
  b_releases = rel.(b)
  b_again = rel.(b)
  a_retakes = try.(a)
  rel.(a)
  pool.checkin(a)
  pool.checkin(b)
  { a_takes: a_takes, b_refused_try: !b_refused, order: order, b_releases: b_releases, b_release_again: b_again, a_retakes: a_retakes }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
