# transactionsx3, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)

LOG = []

class Account < ActiveRecord::Base
  after_commit { LOG << "commit1:#{name}" }
  after_commit { LOG << "commit2:#{name}" }
  after_rollback { LOG << "rollback:#{name}" }
end
class Journal < ActiveRecord::Base
  self.table_name = "journal"
end
# journal rows whose callbacks can raise: memo "raise_commit" / "raise_rollback"
class Ledger < ActiveRecord::Base
  self.table_name = "journal"
  after_commit { LOG << "ledger_commit:#{memo}"; raise "commit boom" if memo == "raise_commit" }
  after_rollback { LOG << "ledger_rollback:#{memo}"; raise "rollback boom" if memo == "raise_rollback" }
end

def take_log
  out = LOG.dup
  LOG.clear
  out
end

def exists?(name)
  Account.where(name: name).exists?
end

STEPS = {}

def mk(name) = Account.create!(name: name)
def err(e) = "#{e.class}: #{e.message}"

# T01 three levels of requires_new: the innermost fails, the middle and the outer commit.
STEPS["T01"] = lambda do
  take_log
  inner_failed = false
  Account.transaction do
    mk("t1a")
    Account.transaction(requires_new: true) do
      mk("t1b")
      begin
        Account.transaction(requires_new: true) do
          mk("t1c")
          raise "boom"
        end
      rescue RuntimeError
        inner_failed = true
      end
    end
  end
  { inner_failed: inner_failed, log: take_log, a: exists?("t1a"), b: exists?("t1b"), c: exists?("t1c") }
end

# T02 a savepoint rolled back, then the outer raises: everything is gone, each record rolls back once.
STEPS["T02"] = lambda do
  take_log
  raised = false
  begin
    Account.transaction do
      mk("t2a")
      Account.transaction(requires_new: true) do
        mk("t2b")
        raise ActiveRecord::Rollback
      end
      mk("t2c")
      raise "outer boom"
    end
  rescue RuntimeError
    raised = true
  end
  { raised: raised, log: take_log, a: exists?("t2a"), b: exists?("t2b"), c: exists?("t2c") }
end

# T03 Rollback is swallowed by the block that raised it; what the blocks return.
STEPS["T03"] = lambda do
  take_log
  inner = nil
  joined = nil
  outer = Account.transaction do
    mk("t3a")
    inner = Account.transaction(requires_new: true) do
      mk("t3b")
      raise ActiveRecord::Rollback
    end
    joined = Account.transaction do
      mk("t3c")
      :joined_value
    end
    :outer_value
  end
  { outer: outer, inner: inner, joined: joined, log: take_log, a: exists?("t3a"), b: exists?("t3b"), c: exists?("t3c") }
end

# T04 isolation levels: the level the transaction sees; refused inside a transaction.
STEPS["T04"] = lambda do
  levels = %i[read_uncommitted read_committed repeatable_read serializable]
  seen = levels.to_h do |lv|
    v = begin
      Account.transaction(isolation: lv) do
        DIALECT == :postgres ? Account.connection.select_value("SELECT current_setting('transaction_isolation')") : (Account.count; "ran")
      end
    rescue => e
      err(e)
    end
    [lv.to_s, v]
  end
  nested = begin
    Account.transaction { Account.transaction(requires_new: true, isolation: :serializable) { 1 } }
  rescue => e
    err(e)
  end
  { seen: seen, nested: nested }
end

# T05 after_rollback that raises: every rollback callback runs, the error reaches the caller.
STEPS["T05"] = lambda do
  take_log
  raised = nil
  begin
    Account.transaction do
      Ledger.create!(account_id: 1, delta: 1, memo: "raise_rollback")
      Ledger.create!(account_id: 1, delta: 2, memo: "second")
      raise ActiveRecord::Rollback
    end
  rescue => e
    raised = err(e)
  end
  { raised: raised, log: take_log, rows: Ledger.where(memo: %w[raise_rollback second]).count }
end

# T06 after_commit that raises: the transaction has committed, the error reaches the caller.
STEPS["T06"] = lambda do
  take_log
  raised = nil
  begin
    Account.transaction do
      Ledger.create!(account_id: 1, delta: 3, memo: "raise_commit")
      Ledger.create!(account_id: 1, delta: 4, memo: "after")
    end
  rescue => e
    raised = err(e)
  end
  { raised: raised, log: take_log, rows: Ledger.where(memo: %w[raise_commit after]).count }
end

# T07 a transaction after every idle connection was dropped (disconnect!): the pool reconnects.
STEPS["T07"] = lambda do
  Account.connection_pool.disconnect!
  value = Account.transaction { mk("t7a"); :ok }
  Account.connection_pool.disconnect!
  { value: value, a: exists?("t7a"), count: Account.count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
