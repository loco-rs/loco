# frozen_string_literal: true

# Dumps, through Rails itself, the Rails test schema DDL for one adapter and
# (with --fixtures) every fixture set's rows with their exact ids.
#
# Usage (see dump.sh): ruby -I<ar>/test bin/dump.rb <schema_out.sql> [fixtures_dir]
# with ARCONN/ARCONFIG/ORACLE_AR_ROOT set as for bin/run_ar.rb.
#
# Schema: cases/helper connects and loads test/schema/schema.rb plus the
# adapter-specific schema (support/load_schema_helper.rb). The DDL is then read
# back: SQLite from sqlite_master, PostgreSQL via Rails' structure_dump
# (pg_dump), MySQL via SHOW CREATE TABLE/VIEW (no mysqldump here).
#
# Fixtures: each fixture set is loaded alone with ActiveRecord::FixtureSet
# .create_fixtures, then every table it filled is read back and its rows are
# typed through the column's cast type and serialized with Oracle.ser.

ENV["ORACLE_OUT"] ||= "/dev/null"
require "cases/helper"
require_relative "../lib/oracle_common"

schema_out, fixtures_dir = ARGV
conn = ActiveRecord::Base.lease_connection
adapter = conn.adapter_name.downcase

def ddl_sqlite(conn)
  rows = conn.select_rows("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid")
  rows.map { |_, _, sql| sql.strip + ";\n" }.join("\n")
end

def ddl_postgres(conn)
  require "tempfile"
  f = Tempfile.new(["schema", ".sql"])
  db_config = ActiveRecord::Base.connection_pool.db_config
  ActiveRecord::Tasks::DatabaseTasks.structure_dump(db_config, f.path)
  File.read(f.path)
end

def ddl_mysql(conn)
  out = +""
  conn.select_rows("SHOW FULL TABLES").sort_by(&:first).each do |name, type|
    if type == "VIEW"
      out << conn.select_rows("SHOW CREATE VIEW `#{name}`").first[1] << ";\n\n"
    else
      out << conn.select_rows("SHOW CREATE TABLE `#{name}`").first[1] << ";\n\n"
    end
  end
  out
end

ddl = case adapter
      when /sqlite/ then ddl_sqlite(conn)
      when /postgres/ then ddl_postgres(conn)
      else ddl_mysql(conn)
      end

# Rails' second test database (arunit2, schema.rb "Course.lease_connection.create_table ...")
# holds courses, colleges, professors, courses_professors and a second `dogs`.
# The first four are appended to the schema (D208) so models over them can be
# ported (has_many_associations_test#test_has_many_build_with_options).
# `dogs` is left out on purpose: the main database already has a `dogs` table
# (a different shape), and the harness loads both databases into ONE schema, so
# a second CREATE TABLE dogs would clash.
# The DDL is read back from the arunit2 connection exactly as for the main one
# (SQLite: sqlite_master; PostgreSQL: Rails' structure_dump, i.e. pg_dump).
ARUNIT2_TABLES = %w[courses colleges professors courses_professors].freeze

def ddl_arunit2_sqlite(c2)
  list = ARUNIT2_TABLES.map { |t| c2.quote(t) }.join(", ")
  c2.select_rows("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL AND tbl_name IN (#{list}) ORDER BY rowid")
    .map { |(sql)| sql.strip + ";\n" }.join("\n")
end

def ddl_arunit2_postgres(c2)
  require "tempfile"
  f = Tempfile.new(["schema2", ".sql"])
  db_config = c2.pool.db_config
  tasks = ActiveRecord::Tasks::DatabaseTasks
  saved = tasks.structure_dump_flags
  # sequences are listed too: pg_dump -t does not follow serial ownership
  tasks.structure_dump_flags = ARUNIT2_TABLES.flat_map { |t| ["-t", t, "-t", "#{t}_id_seq"] }
  begin
    tasks.structure_dump(db_config, f.path)
  ensure
    tasks.structure_dump_flags = saved
  end
  body = File.read(f.path)
  start = body.index("--\n-- Name:") or raise "arunit2 dump has no objects"
  stop = body.index("--\n-- PostgreSQL database dump complete") || body.size
  body[start...stop].rstrip + "\n"
end

c2 = ARUnit2Model.lease_connection
extra = case adapter
        when /sqlite/ then ddl_arunit2_sqlite(c2)
        when /postgres/ then ddl_arunit2_postgres(c2)
        end
if extra
  ddl = ddl.rstrip + "\n\n-- arunit2 tables (Rails' second test database; `dogs` omitted: it clashes with the main `dogs`)\n\n" + extra
end
header = "-- Rails test schema (activerecord/test/schema/schema.rb + #{adapter} specific schema)\n" \
         "-- loaded by Rails #{ActiveRecord::VERSION::STRING} on #{adapter}; produced by loco-orm-conformance/oracle/bin/dump.rb\n\n"
File.write(schema_out, header + ddl)
warn "schema: #{schema_out} (#{ddl.bytesize} bytes)"

exit!(0) unless fixtures_dir

# ---- fixtures --------------------------------------------------------------
# Models are loaded so fixture sets find their classes as the tests do. Some
# model files need others first, so failures are retried for a few passes.
pending = Dir[File.join(MODELS_ROOT, "**", "*.rb")].sort
3.times do
  pending = pending.reject do |m|
    require m
    true
  rescue StandardError, LoadError, NotImplementedError
    false
  end
end
warn "models not loadable: #{pending.map { |m| m.delete_prefix(MODELS_ROOT + "/") }.join(", ")}" unless pending.empty?

def read_table(conn, table)
  cols = conn.columns(table)
  pk = Array(conn.primary_key(table))
  # D3001: a table without a primary key keeps its physical insertion order (Rails'
  # unordered selects, e.g. a habtm preload, return it); sorting by every column hid it.
  order = if pk.empty?
            conn.adapter_name =~ /sqlite/i ? "rowid" : cols.map { |c| conn.quote_column_name(c.name) }.join(", ")
          else
            pk.map { |c| conn.quote_column_name(c) }.join(", ")
          end
  rows = conn.select_rows("SELECT #{cols.map { |c| conn.quote_column_name(c.name) }.join(", ")} FROM #{conn.quote_table_name(table)} ORDER BY #{order}")
  types = cols.map { |c| c.fetch_cast_type(conn) }
  {
    "table" => table,
    "primary_key" => pk,
    "columns" => cols.map { |c| { "name" => c.name, "sql_type" => c.sql_type, "null" => c.null } },
    "rows" => rows.map { |r| cols.each_with_index.to_h { |c, i| [c.name, Oracle.ser(types[i].deserialize(r[i]))] } },
  }
end

FileUtils.mkdir_p(fixtures_dir)
names = Dir[File.join(FIXTURES_ROOT, "**", "*.yml")].map { |f| f.delete_prefix(FIXTURES_ROOT + "/").delete_suffix(".yml") }.sort
index = {}
names.each do |name|
  entry = { "set" => name }
  begin
    ActiveRecord::FixtureSet.reset_cache
    sets = ActiveRecord::FixtureSet.create_fixtures(FIXTURES_ROOT, [name])
    fs = sets.first
    entry["model_class"] = fs.model_class&.name
    entry["table"] = fs.table_name
    tables = fs.table_rows.keys
    pk = fs.model_class&.primary_key
    if pk.is_a?(String)
      entry["labels"] = fs.fixtures.to_h do |label, fx|
        explicit = fx.to_hash[pk]
        [label, explicit.nil? ? ActiveRecord::FixtureSet.identify(label, fs.model_class.type_for_attribute(pk).type) : explicit]
      end.sort_by { |k, _| k.to_s }.to_h
    end
    entry["tables"] = tables.map { |t| read_table(conn, t) }
  rescue StandardError => e
    entry["error"] = "#{e.class}: #{e.message.to_s.lines.first.to_s.strip[0, 300]}"
  end
  index[name] = entry["error"] ? { "error" => entry["error"] } : { "tables" => entry["tables"].map { |t| [t["table"], t["rows"].size] }.to_h }
  File.write(File.join(fixtures_dir, name.gsub("/", "__") + ".json"), JSON.pretty_generate(Oracle.ser(entry)) + "\n")
end
File.write(File.join(fixtures_dir, "_index.json"), JSON.pretty_generate(index) + "\n")
warn "fixtures: #{index.size} sets, #{index.count { |_, v| v["error"] }} failed to load"
exit!(0)
