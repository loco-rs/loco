# lockingx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base
  self.locking_column = "rev"
end

STEPS = {}

def clause(sql)
  sql[/ (FOR [A-Z ]+)\z/, 1]
end

STEPS["L01"] = lambda do
  base = Item.where(id: 1)
  { update: clause(base.lock.to_sql), skip_locked: clause(base.lock("FOR UPDATE SKIP LOCKED").to_sql),
    nowait: clause(base.lock("FOR UPDATE NOWAIT").to_sql), no_key: clause(base.lock("FOR NO KEY UPDATE").to_sql),
    key_share: clause(base.lock("FOR KEY SHARE").to_sql), share: clause(base.lock("FOR SHARE").to_sql),
    off: clause(base.lock(false).to_sql) }
end

STEPS["L02"] = lambda do
  next({ unsupported: true }) if DIALECT == :sqlite

  ids = nil
  Item.transaction do
    Item.lock.find(1)
    ids = Thread.new { Item.connection_pool.with_connection { Item.lock("FOR UPDATE SKIP LOCKED").order(:id).pluck(:id) } }.value
  end
  { skipped: ids }
end

STEPS["L03"] = lambda do
  next({ unsupported: true }) if DIALECT == :sqlite

  label = nil
  Item.transaction do
    Item.lock.find(1)
    label = Thread.new do
      Item.connection_pool.with_connection do
        Item.transaction { Item.lock("FOR UPDATE NOWAIT").where(id: 1).to_a }
        nil
      rescue ActiveRecord::LockWaitTimeout
        "lock_timeout"
      rescue StandardError => e
        e.class.name
      end
    end.value
  end
  { label: label }
end

STEPS["L04"] = lambda do
  seen = []
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, p|
    next if p[:name] == "SCHEMA"

    sql = p[:sql].to_s
    seen << sql.split.first
  end
  item = Item.find(2)
  seen.clear
  item.with_lock do
    item.with_lock do
      item.update!(balance: item.balance + 1)
    end
  end
  ActiveSupport::Notifications.unsubscribe(sub)
  { statements: seen, balance: Item.find(2).balance }
end

STEPS["L05"] = lambda do
  a = Item.find(3)
  b = Item.find(3)
  a.update!(balance: 31)
  after = a.rev
  stale = begin
    b.update!(balance: 32)
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  del = begin
    b.destroy
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  { rev: after, update: stale, delete: del, stored: Item.find(3).attributes.slice("balance", "rev") }
end

STEPS["L06"] = lambda do
  a = Item.create!(name: "f")
  b = Item.find(a.id)
  a.update!(balance: 1)
  update = begin
    b.update!(balance: 2)
    nil
  rescue ActiveRecord::StaleObjectError => e
    e.message
  end
  del = begin
    b.destroy
    nil
  rescue ActiveRecord::StaleObjectError => e
    e.message
  end
  { update: update, delete: del }
end

STEPS["L07"] = lambda do
  a = Item.create!(name: "g")
  id = a.id
  copy = Item.find(id)
  a.update_columns(balance: 5)
  after_cols = Item.find(id)
  copy.update!(balance: 6)
  after_update = Item.find(id)
  all = Item.where(id: id).update_all(balance: 7)
  after_all = Item.find(id)
  stale = begin
    copy.update!(balance: 8)
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  { cols: [a.balance, a.rev, after_cols.rev], update: [copy.rev, after_update.rev], all: [all, after_all.balance, after_all.rev], stale: stale }
end

STEPS["L08"] = lambda do
  a = Item.create!(name: "h")
  id = a.id
  copy = Item.find(id)
  Item.find(id).update!(balance: 11)
  stale = begin
    copy.update!(balance: 12)
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  a.reload
  held = Item.find(id)
  fresh = Item.find(id)
  fresh.update!(balance: 13)
  again = begin
    held.update!(balance: 14)
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  stored = Item.find(id)
  { stale: stale, reloaded: [fresh.rev, fresh.balance], again: again, stored: [stored.balance, stored.rev] }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
