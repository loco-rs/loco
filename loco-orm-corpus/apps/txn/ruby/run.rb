# txn, ActiveRecord side. Loco's migrations own the schema.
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

def take_log
  out = LOG.dup
  LOG.clear
  out
end

def exists?(name)
  Account.where(name: name).exists?
end

STEPS = {}

STEPS["X01"] = lambda do
  value = Account.transaction { 42 }
  Account.transaction { raise ActiveRecord::Rollback }
  { value: value, rollback_value: nil }
end

STEPS["X02"] = lambda do
  take_log
  Account.transaction { Account.create!(name: "n1") }
  committed = take_log
  Account.transaction do
    Account.create!(name: "n2")
    raise ActiveRecord::Rollback
  end
  rolled = take_log
  { committed: committed, rolled_back: rolled, n1: exists?("n1"), n2: exists?("n2") }
end

STEPS["X03"] = lambda do
  take_log
  inner_failed = false
  Account.transaction do
    Account.create!(name: "n3")
    begin
      Account.transaction(requires_new: true) do
        Account.create!(name: "n4")
        raise "boom"
      end
    rescue RuntimeError
      inner_failed = true
    end
  end
  { inner_failed: inner_failed, log: take_log, n3: exists?("n3"), n4: exists?("n4") }
end

STEPS["X04"] = lambda do
  take_log
  Account.transaction do
    Account.create!(name: "n5")
    Account.transaction do
      Account.create!(name: "n6")
      raise ActiveRecord::Rollback
    end
  end
  { log: take_log, n5: exists?("n5"), n6: exists?("n6") }
end

STEPS["X05"] = lambda do
  take_log
  Account.transaction(joinable: false) do
    Account.create!(name: "n7")
    Account.transaction do
      Account.create!(name: "n8")
      raise ActiveRecord::Rollback
    end
  end
  { log: take_log, n7: exists?("n7"), n8: exists?("n8") }
end

STEPS["X06"] = lambda do
  take_log
  Account.transaction do
    Account.create!(name: "n9")
    Account.transaction(requires_new: true) { Account.create!(name: "n10") }
    Account.create!(name: "n11")
    raise "log not empty: #{LOG}" unless LOG.empty?
  end
  { log: take_log }
end

STEPS["X07"] = lambda do
  take_log
  Account.transaction { Account.find_by!(name: "a").touch }
  { log: take_log }
end

STEPS["X08"] = lambda do
  take_log
  raised = false
  begin
    Account.transaction do
      Account.create!(name: "n12")
      raise "boom"
    end
  rescue RuntimeError
    raised = true
  end
  { raised: raised, log: take_log, n12: exists?("n12") }
end

STEPS["X09"] = lambda do
  next "n/a" if DIALECT == :sqlite

  Account.transaction(isolation: :serializable) do
    Account.connection.select_value("SELECT current_setting('transaction_isolation')")
  end
end

STEPS["X10"] = lambda do
  take_log
  Account.transaction do
    Account.find_by!(name: "c").destroy
    raise ActiveRecord::Rollback
  end
  { log: take_log, c: exists?("c") }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
