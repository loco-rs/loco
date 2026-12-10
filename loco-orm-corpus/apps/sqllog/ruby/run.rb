# Sqllog corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "stringio"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Item < ActiveRecord::Base; end

class ItemTags < ActiveRecord::Base
  self.table_name = "item_tags"
end

# The log, as ActiveRecord::LogSubscriber writes it, without colour or a logger prefix.
LOG = StringIO.new
ActiveRecord::Base.logger = Logger.new(LOG).tap do |l|
  l.formatter = proc { |_sev, _t, _prog, msg| "#{msg}\n" }
  l.level = Logger::DEBUG
end
ActiveSupport::LogSubscriber.colorize_logging = false

# Statement notifications, for the payload steps.
EVENTS = []
ActiveSupport::Notifications.subscribe("sql.active_record") { |*, payload| EVENTS << payload }

def mask(line)
  line.sub(/\((\d+\.\d)ms\)/, "(Xms)")
end

def lines
  out = LOG.string.lines.map(&:chomp).reject(&:empty?).map { |l| mask(l.sub(/\A\s+/, "")) }
  LOG.truncate(0)
  LOG.rewind
  out.reject { |l| l.match?(/TRANSACTION|SAVEPOINT|\A(BEGIN|COMMIT)/i) || l.start_with?("↳") }
end

def reset!
  LOG.truncate(0)
  LOG.rewind
  EVENTS.clear
end

STEPS = {}

STEPS["L01"] = lambda do
  reset!
  Item.find(1)
  Item.where(title: "alpha").to_a
  Item.where(title: "it's \"quoted\"").exists?
  Item.count
  Item.order(:id).pluck(:title)
  Item.where(qty: [1, 2]).to_a
  begin
    Item.find(99)
  rescue ActiveRecord::RecordNotFound
    nil
  end
  lines
end

STEPS["L02"] = lambda do
  reset!
  made = Item.create!(title: "made", body: "text", data: "\x01\x02\x03".b, day: Date.new(2026, 3, 2),
                      at: NOW, qty: 5, price: BigDecimal("1.50"), flag: true)
  Item.create!(title: "plain", at: NOW, qty: 0, flag: false)
  made.update!(title: "renamed", qty: 6)
  made.destroy
  lines
end

STEPS["L03"] = lambda do
  reset!
  Item.where("qty >= 0").to_a
  loads = EVENTS.reject { |e| e[:name] == "SCHEMA" }.map { |e| { name: e[:name], cached: e[:cached] || false, async: e[:async] || false, row_count: e[:row_count] } }
  EVENTS.clear
  Item.where("qty >= 100").update_all(flag: true)
  writes = EVENTS.reject { |e| e[:name] == "SCHEMA" || e[:sql].match?(/\A\s*(BEGIN|COMMIT)/i) }.map { |e| { name: e[:name], row_count: e[:row_count] } }
  { load: loads, update_all: writes }
end

STEPS["L04"] = lambda do
  reset!
  Item.cache do
    Item.find(1)
    Item.find(1)
  end
  evs = EVENTS.reject { |e| e[:name] == "SCHEMA" }
  { lines: lines, cached: evs.map { |e| e[:cached] || false } }
end

STEPS["L05"] = lambda do
  next({ skipped: "postgres-only" }) unless IS_PG
  reset!
  ItemTags.create!(tags: ["a", "b c"])
  lines
end

STEPS["L06"] = lambda do
  reset!
  Item.create!(title: "cast", body: "b", day: Date.new(2026, 3, 2), at: NOW, qty: 2, price: BigDecimal("2.00"), flag: true)
  Item.where(title: "cast").to_a
  EVENTS.reject { |e| e[:name].nil? || %w[SCHEMA TRANSACTION].include?(e[:name]) }.map do |e|
    { name: e[:name], binds: e[:binds].size,
      type_casted_binds: e[:type_casted_binds].map { |v| v.is_a?(BigDecimal) ? v.to_s("F") : (v.respond_to?(:utc) ? v.utc.strftime("%Y-%m-%d %H:%M:%S") : v) } }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
