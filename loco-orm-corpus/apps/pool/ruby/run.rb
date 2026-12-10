# pool, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres
BASE_CONFIG = ActiveRecord::Base.connection_db_config.configuration_hash
POOLS = []

# A fresh pool of `max` connections whose checkout waits `timeout` seconds.
def fresh_pool(max, timeout)
  klass = Class.new(ActiveRecord::Base) { self.abstract_class = true }
  Object.const_set("PoolBase#{POOLS.size}", klass)
  klass.establish_connection(BASE_CONFIG.merge(pool: max, checkout_timeout: timeout))
  POOLS << klass
  klass.connection_pool
end

# [open, busy, idle, waiting] as Rails' pool.stat reports connections, busy, idle, waiting.
def stat(pool)
  s = pool.stat
  [s[:connections], s[:busy], s[:idle], s[:waiting]]
end

def normalized(message) = message.gsub(/\d+(\.\d+)?/, "N")

STEPS = {}

STEPS["Q01"] = lambda do
  pool = fresh_pool(3, 1.0)
  initial = stat(pool)
  conns = Array.new(3) { pool.checkout }
  leased = stat(pool)
  conns.each { |c| pool.checkin(c) }
  { max: 3, initial: initial, leased: leased, released: stat(pool) }
end

STEPS["Q02"] = lambda do
  pool = fresh_pool(2, 1.0)
  inside = nil
  v = pool.with_connection do |c|
    inside = stat(pool)
    c.select_value("SELECT 1").to_i
  end
  { inside: inside, value: v, after: stat(pool) }
end

STEPS["Q03"] = lambda do
  pool = fresh_pool(1, 0.25)
  held = pool.checkout
  out = begin
    pool.checkout
    { error: nil }
  rescue ActiveRecord::ConnectionTimeoutError => e
    { class: "pool_timeout", timeout: e.message[/within ([\d.]+) seconds/, 1], message: normalized(e.message) }
  end
  pool.checkin(held)
  out
end

STEPS["Q04"] = lambda do
  pool = fresh_pool(2, 5.0)
  top = 0
  lock = Mutex.new
  done = 0
  threads = Array.new(6) do
    Thread.new do
      pool.with_connection do |c|
        lock.synchronize { top = [top, pool.stat[:busy]].max }
        sleep 0.1
        lock.synchronize { done += c.select_value("SELECT 1").to_i }
      end
    end
  end
  threads.each(&:join)
  { done: done, never_over_pool: top <= 2, after: stat(pool) }
end

STEPS["Q05"] = lambda do
  pool = fresh_pool(2, 0.2)
  threads = Array.new(4) do
    Thread.new do
      pool.with_connection { sleep 0.7; "ok" }
    rescue ActiveRecord::ConnectionTimeoutError
      "pool_timeout"
    end
  end
  threads.map(&:value).sort
end

STEPS["Q06"] = lambda do
  pool = fresh_pool(2, 1.0)
  a = pool.checkout
  b = pool.checkout
  pool.checkin(a)
  pool.checkin(b)
  before = stat(pool)
  pool.disconnect!
  after_disconnect = stat(pool)
  v = pool.with_connection { |c| c.select_value("SELECT 1").to_i }
  { before: before, after_disconnect: after_disconnect, value: v, after_use: stat(pool) }
end

STEPS["Q07"] = lambda do
  next { n_a: "sqlite" } unless IS_PG

  pool = fresh_pool(2, 1.0)
  a = pool.checkout
  b = pool.checkout
  pid = a.select_value("SELECT pg_backend_pid()").to_i
  killed = b.select_value("SELECT pg_terminate_backend(#{pid})")
  sleep 0.3
  dead = begin
    a.select_value("SELECT 1")
    "ok"
  rescue ActiveRecord::ConnectionFailed, ActiveRecord::ConnectionNotEstablished
    "connection_lost"
  end
  a.verify!
  again = a.select_value("SELECT 1").to_i
  new_pid = a.select_value("SELECT pg_backend_pid()").to_i
  { terminated: killed, after_kill: dead, after_verify: again, new_backend: new_pid != pid }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
