# Locks, ActiveRecord side (D1846). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class Account < ActiveRecord::Base
  has_many :entries
end
class Entry < ActiveRecord::Base
  belongs_to :account
end

def acct(a) = { id: a.id, balance: a.balance, v: a.lock_version }
def lock_label(e) = e.is_a?(ActiveRecord::StaleObjectError) ? "stale" : e.class.name
def notes(prefix) = Entry.where("note LIKE ?", "#{prefix}%").order(:id).pluck(:note)
def entry(note) = Entry.create!(account_id: 1, delta: 1, note: note, created_at: NOW)

STEPS = {}

# K01 with_lock: re-read FOR UPDATE inside a transaction, change, save.
STEPS["K01"] = lambda do
  a = Account.find(1)
  a.with_lock do
    a.balance += 50
    a.save!
  end
  acct(Account.find(1))
end

# K02 lock SQL: FOR UPDATE on PostgreSQL, nothing on SQLite.
STEPS["K02"] = lambda do
  upd = Account.where(id: 1).lock.to_sql.include?("FOR UPDATE")
  upd_true = Account.where(id: 1).lock(true).to_sql.include?("FOR UPDATE")
  share = Account.where(id: 1).lock("FOR SHARE").to_sql.include?("FOR SHARE")
  { update: upd, update_true: upd_true, share: share }
end

# K03 lock!: a fresh read of the row inside the lock.
STEPS["K03"] = lambda do
  a = Account.find(2)
  Account.where(id: 2).update_all(balance: 250)
  stale_view = a.balance
  a.lock!
  { before: stale_view, locked: acct(a) }
end

# K04 optimistic conflict.
STEPS["K04"] = lambda do
  h1 = Account.find(3)
  h2 = Account.find(3)
  h1.update!(balance: 310)
  lost = begin
    h2.update!(balance: 320)
    nil
  rescue ActiveRecord::StaleObjectError => e
    lock_label(e)
  end
  { first: acct(h1), lost: lost, now: acct(Account.find(3)) }
end

# K05 retry after a stale write, from a fresh read.
STEPS["K05"] = lambda do
  attempts = 0
  begin
    attempts += 1
    a = Account.find(4)
    Account.find(4).update!(balance: 410) if attempts == 1
    a.update!(balance: a.balance + 5)
  rescue ActiveRecord::StaleObjectError
    retry if attempts < 3
    raise
  end
  { attempts: attempts, now: acct(Account.find(4)) }
end

# K06 lock_version on update_all (untouched) and update_counters (moved).
STEPS["K06"] = lambda do
  Account.where(id: 5).update_all(balance: 501)
  after_update_all = Account.find(5).lock_version
  Account.update_counters(5, balance: 1)
  { update_all: after_update_all, counters: acct(Account.find(5)) }
end

# K07 touch moves the lock version.
STEPS["K07"] = lambda do
  a = Account.find(1)
  before = a.lock_version
  a.touch
  { before: before, after: a.lock_version, stored: Account.find(1).lock_version }
end

# K08 a stale delete.
STEPS["K08"] = lambda do
  h1 = Account.find(2)
  h2 = Account.find(2)
  h1.update!(balance: 1)
  lost = begin
    h2.destroy
    nil
  rescue ActiveRecord::StaleObjectError => e
    lock_label(e)
  end
  { lost: lost, exists: Account.exists?(2), now: acct(Account.find(2)) }
end

# K09 an error in with_lock rolls the block back.
STEPS["K09"] = lambda do
  a = Account.find(3)
  before = a.balance
  raised = begin
    a.with_lock do
      a.update!(balance: 0)
      raise "boom"
    end
    false
  rescue RuntimeError
    true
  end
  { raised: raised, before: before, now: Account.find(3).balance }
end

# K10 requires_new + Rollback: the savepoint only.
STEPS["K10"] = lambda do
  Account.transaction do
    entry("k10-outer")
    Account.transaction(requires_new: true) do
      entry("k10-inner")
      raise ActiveRecord::Rollback
    end
  end
  notes("k10-")
end

# K11 two savepoint levels.
STEPS["K11"] = lambda do
  Account.transaction do
    entry("k11-outer")
    Account.transaction(requires_new: true) do
      entry("k11-i1")
      Account.transaction(requires_new: true) do
        entry("k11-i2")
        raise ActiveRecord::Rollback
      end
    end
  end
  notes("k11-")
end

# K12 an error inside a savepoint, rescued in the outer block.
STEPS["K12"] = lambda do
  Account.transaction do
    entry("k12-a")
    begin
      Account.transaction(requires_new: true) do
        entry("k12-b")
        raise ArgumentError
      end
    rescue ArgumentError
      nil
    end
    entry("k12-c")
  end
  notes("k12-")
end

# K13 an outer rollback takes a released savepoint with it.
STEPS["K13"] = lambda do
  Account.transaction do
    entry("k13-outer")
    Account.transaction(requires_new: true) { entry("k13-inner") }
    raise ActiveRecord::Rollback
  end
  notes("k13-")
end

def isolation_step(level)
  Account.transaction(isolation: level) do
    { level: Account.connection.select_value("SHOW transaction_isolation") }
  end
rescue ActiveRecord::TransactionIsolationError
  { unsupported: true }
end

# K14, K15 isolation levels (PostgreSQL; SQLite refuses).
STEPS["K14"] = lambda { isolation_step(:serializable) }
STEPS["K15"] = lambda { isolation_step(:repeatable_read) }

# K16 advisory locks: a second session cannot take what the first holds.
STEPS["K16"] = lambda do
  next { unsupported: true } unless IS_PG
  pool = ActiveRecord::Base.connection_pool
  c1 = pool.checkout
  c2 = pool.checkout
  take = ->(c) { c.select_value("SELECT pg_try_advisory_lock(42)") }
  a = take.(c1)
  b = take.(c2)
  c1.select_value("SELECT pg_advisory_unlock(42)")
  b2 = take.(c2)
  c2.select_value("SELECT pg_advisory_unlock(42)")
  pool.checkin(c1)
  pool.checkin(c2)
  { first: a, second: b, after_release: b2 }
end

# K17 lock_version of a new row, an update, and a save with nothing to write.
STEPS["K17"] = lambda do
  a = Account.create!(owner: "frank", balance: 1)
  created = a.lock_version
  a.update!(balance: 2)
  updated = a.lock_version
  a.save!
  { created: created, updated: updated, noop: a.lock_version, stored: Account.find(a.id).lock_version }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
