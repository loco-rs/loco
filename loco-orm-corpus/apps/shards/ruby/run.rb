# shards, ActiveRecord side. Loco's migrations own the schema of the default shard; `run` creates the others.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

PATH, *wanted = ARGV
path = PATH
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

def shard_config(schema_or_file)
  if DIALECT == :postgres
    base = { url: PATH, pool: 8 }
    schema_or_file ? base.merge(schema_search_path: "shard_#{schema_or_file}") : base
  else
    file = schema_or_file ? "#{PATH}.#{schema_or_file}" : PATH
    { adapter: "sqlite3", database: file, pool: 8 }
  end
end

# the two extra shards, fresh, with the same table
%w[two three].each do |name|
  if DIALECT == :postgres
    ActiveRecord::Base.connection.execute("DROP SCHEMA IF EXISTS shard_#{name} CASCADE")
    ActiveRecord::Base.connection.execute("CREATE SCHEMA shard_#{name}")
  else
    File.delete("#{path}.#{name}") if File.exist?("#{path}.#{name}")
  end
end

class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
  connects_to shards: {
    default: { writing: shard_config(nil), reading: shard_config(nil).merge(replica: true) },
    two: { writing: shard_config("two"), reading: shard_config("two").merge(replica: true) },
    three: { writing: shard_config("three"), reading: shard_config("three").merge(replica: true) }
  }
end

class Item < ApplicationRecord; end

%i[two three].each do |shard|
  ApplicationRecord.connected_to(shard: shard) do
    ApplicationRecord.connection.create_table(:items) do |t|
      t.string :name, limit: 32, null: false
      t.integer :qty, default: 0, null: false
    end
  end
end

def label(e)
  case e
  when ActiveRecord::ReadOnlyError then "read_only"
  else "#{e.class}:#{e.message}"
  end
end

def names
  Item.order(:name).pluck(:name)
end

def add(name)
  Item.create!(name: name).id
end

STEPS = {}

STEPS["H01"] = lambda do
  inside = ApplicationRecord.connected_to(shard: :two) { ApplicationRecord.current_shard.to_s }
  { outside: ApplicationRecord.current_shard.to_s, inside: inside, after: ApplicationRecord.current_shard.to_s }
end

STEPS["H02"] = lambda do
  add("default-1")
  ApplicationRecord.connected_to(shard: :two) { add("two-1") }
  ApplicationRecord.connected_to(shard: :three) { add("three-1"); add("three-2") }
  {
    default: names,
    two: ApplicationRecord.connected_to(shard: :two) { names },
    three: ApplicationRecord.connected_to(shard: :three) { names }
  }
end

STEPS["H03"] = lambda do
  {
    default: add("id-d"),
    two: ApplicationRecord.connected_to(shard: :two) { add("id-t") },
    three: ApplicationRecord.connected_to(shard: :three) { add("id-h") }
  }
end

STEPS["H04"] = lambda do
  out = {}
  ApplicationRecord.connected_to(shard: :two) do
    out[:outer] = ApplicationRecord.current_shard.to_s
    ApplicationRecord.connected_to(shard: :three) do
      out[:inner] = ApplicationRecord.current_shard.to_s
      ApplicationRecord.connected_to(shard: :default) { out[:default_inside] = ApplicationRecord.current_shard.to_s }
    end
    out[:after_inner] = ApplicationRecord.current_shard.to_s
  end
  { outer: out[:outer], inner: out[:inner], after_inner: out[:after_inner], default_inside: out[:default_inside] }
end

STEPS["H05"] = lambda do
  ApplicationRecord.connected_to(role: :reading, shard: :two) do
    count = Item.count
    write = begin
      Item.create!(name: "nope")
      "ok"
    rescue StandardError => e
      label(e)
    end
    { count: count, write: write, shard: ApplicationRecord.current_shard.to_s, role: ApplicationRecord.current_role.to_s }
  end
end

STEPS["H06"] = lambda do
  ApplicationRecord.connected_to(shard: :two) do
    inner = ApplicationRecord.connected_to(role: :reading) { [ApplicationRecord.current_shard.to_s, ApplicationRecord.current_role.to_s] }
    { shard: inner[0], role: inner[1], back: ApplicationRecord.current_role.to_s }
  end
end

STEPS["H07"] = lambda do
  ApplicationRecord.prohibit_shard_swapping do
    swap = begin
      ApplicationRecord.connected_to(shard: :two) { "swapped" }
      nil
    rescue ArgumentError => e
      e.message
    end
    inner = ApplicationRecord.connected_to(role: :reading) { [ApplicationRecord.current_role.to_s, ApplicationRecord.current_shard.to_s] }
    { swap: swap, role_ok: inner[0], shard: inner[1] }
  end
end

STEPS["H08"] = lambda do
  msg = begin
    ApplicationRecord.connected_to(shard: :nope) { Item.count }
    nil
  rescue StandardError => e
    e.message
  end
  { error: msg }
end

STEPS["H09"] = lambda do
  ApplicationRecord.connected_to(shard: :two) do
    Item.transaction do
      Item.create!(name: "tx-two")
      raise ActiveRecord::Rollback
    end
  end
  add("tx-default")
  { two_has_tx: ApplicationRecord.connected_to(shard: :two) { names }.include?("tx-two"),
    default_has: names.include?("tx-default") }
end

STEPS["H10"] = lambda do
  {
    default: Item.count,
    two: ApplicationRecord.connected_to(shard: :two) { Item.count },
    three: ApplicationRecord.connected_to(shard: :three) { Item.count }
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
