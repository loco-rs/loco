# Multidb, ActiveRecord side (XF, D2501). `ruby run.rb <sqlite-path|pg-url> [MD01 ..]` prints one
# {"step","value"} line per step. The replica and shard databases are made here, as the Loco side makes its own.
ENV["RAILS_ENV"] = "test"
require "active_record"
require "json"
require "tmpdir"
require "fileutils"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

DIR = File.join(Dir.tmpdir, "mdb_ruby_#{Process.pid}")
FileUtils.mkdir_p(DIR)

def db_config(name)
  if DIALECT == :postgres
    { adapter: "postgresql", url: path_url, schema_search_path: "mdb_#{name}" }
  else
    { adapter: "sqlite3", database: File.join(DIR, "#{name}.sqlite3") }
  end
end

def path_url = ARGV[0]

# One extra database with the widgets `names` (ids 1..), made with the raw drivers.
def make_db(name, names)
  if DIALECT == :postgres
    require "pg"
    conn = PG.connect(path_url)
    conn.exec("DROP SCHEMA IF EXISTS mdb_#{name} CASCADE")
    conn.exec("CREATE SCHEMA mdb_#{name}")
    conn.exec("SET search_path TO mdb_#{name}")
    conn.exec("CREATE TABLE widgets (id bigserial PRIMARY KEY, name varchar(20) NOT NULL)")
    names.each { |n| conn.exec_params("INSERT INTO widgets (name) VALUES ($1)", [n]) }
    conn.close
  else
    require "sqlite3"
    conn = SQLite3::Database.new(File.join(DIR, "#{name}.sqlite3"))
    conn.execute("CREATE TABLE widgets (id INTEGER PRIMARY KEY AUTOINCREMENT, name varchar(20) NOT NULL)")
    names.each { |n| conn.execute("INSERT INTO widgets (name) VALUES (?)", [n]) }
    conn.close
  end
end

make_db("replica", %w[a b])
make_db("one", %w[s1 s2])
make_db("one_replica", %w[s1])

primary = DIALECT == :postgres ? { adapter: "postgresql", url: path_url } : { adapter: "sqlite3", database: path }
ActiveRecord::Base.configurations = {
  "test" => {
    "primary" => primary,
    "replica" => db_config("replica").merge(replica: true),
    "one" => db_config("one"),
    "one_replica" => db_config("one_replica").merge(replica: true)
  }
}

class MdbRecord < ActiveRecord::Base
  self.abstract_class = true
  connects_to shards: {
    default: { writing: :primary, reading: :replica },
    one: { writing: :one, reading: :one_replica }
  }
end

class Widget < MdbRecord; end

def with(role:, shard: :default, prevent: false, &block)
  MdbRecord.connected_to(role: role, shard: shard, prevent_writes: prevent, &block)
end

def names(role: :writing, shard: :default, prevent: false)
  with(role: role, shard: shard, prevent: prevent) { Widget.order(:id).pluck(:name) }
end

def refusal
  w = yield
  { refused: false, name: w.name }
rescue ActiveRecord::ReadOnlyError => e
  { refused: true, kind: "read_only", message: e.message.split(": ").first }
end

def create(name, role: :writing, shard: :default, prevent: false)
  with(role: role, shard: shard, prevent: prevent) { refusal { Widget.create(name: name) } }
end

STEPS = {}

STEPS["MD01"] = lambda do
  { writing: names, reading: names(role: :reading) }
end

STEPS["MD02"] = lambda do
  refused = create("r1", role: :reading)
  { refused: refused, reading: names(role: :reading), writing: names }
end

STEPS["MD03"] = lambda do
  refused = create("p1", prevent: true)
  seen = names(prevent: true)
  after = create("p2")
  { refused: refused, read: seen, after: after }
end

STEPS["MD04"] = lambda do
  wrote = with(role: :reading) { with(role: :writing) { refusal { Widget.create(name: "n1") } } }
  inside = with(role: :writing, prevent: true) { with(role: :writing, prevent: false) { refusal { Widget.create(name: "n2") } } }
  still = create("n3", prevent: true)
  { writing_in_reading: wrote, off_inside_prevention: inside, outer_still_prevented: still, names: names }
end

STEPS["MD05"] = lambda do
  wrote = create("s3", shard: :one)
  { default: names, one: names(shard: :one), one_reading: names(role: :reading, shard: :one),
    wrote_to_one: wrote, reading_one_write: create("s4", role: :reading, shard: :one) }
end

STEPS["MD06"] = lambda do
  [
    [:writing, :default, false], [:reading, :default, false], [:writing, :default, true],
    [:writing, :one, false], [:reading, :one, false]
  ].map do |role, shard, prevent|
    with(role: role, shard: shard, prevent: prevent) do
      { role: MdbRecord.current_role.to_s, preventing_writes: MdbRecord.current_preventing_writes }
    end
  end
end

STEPS["MD07"] = lambda do
  rows = names
  have = names(role: :reading)
  if DIALECT == :postgres
    conn = PG.connect(path_url)
    conn.exec("SET search_path TO mdb_replica")
    (rows - have).each { |n| conn.exec_params("INSERT INTO widgets (name) VALUES ($1)", [n]) }
    conn.close
  else
    conn = SQLite3::Database.new(File.join(DIR, "replica.sqlite3"))
    (rows - have).each { |n| conn.execute("INSERT INTO widgets (name) VALUES (?)", [n]) }
    conn.close
  end
  MdbRecord.connection_handler.clear_all_connections!
  { before: have, after: names(role: :reading), writing: rows }
end

STEPS["MD08"] = lambda do
  with(role: :writing) { Widget.order(:id).map { |w| [w.id, w.name] } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
