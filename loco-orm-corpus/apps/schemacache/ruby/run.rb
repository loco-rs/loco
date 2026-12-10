# schemacache, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "tmpdir"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base; end
class Legacy < ActiveRecord::Base
  self.table_name = "legacies"
  self.ignored_columns = ["secret"]
end

def pool = ActiveRecord::Base.connection_pool

STEPS = {}

STEPS["K01"] = lambda do
  cols = Item.columns.reject { |c| c.name == "id" }.map { |c| [c.name, c.sql_type, c.null, c.default] }
  { columns: cols, names: Item.column_names }
end

STEPS["K02"] = lambda do
  Item.connection.execute("ALTER TABLE items ADD COLUMN rating integer")
  { names: Item.column_names }
end

STEPS["K03"] = lambda do
  Item.reset_column_information
  { names: Item.column_names }
end

STEPS["K04"] = lambda do
  # What `db:migrate` does: the migration, then the whole schema cache is cleared (database_tasks.rb).
  Item.connection.create_table(:extras) do |t|
    t.string :label, limit: 20, null: false
    t.integer :weight
  end
  pool.schema_cache.clear!
  Item.reset_column_information
  extras = Class.new(ActiveRecord::Base) { self.table_name = "extras" }
  { extras: extras.column_names, items: Item.column_names }
end

STEPS["K05"] = lambda do
  %w[items extras legacies].each { |t| pool.schema_cache.columns_hash(t) }
  file = File.join(Dir.tmpdir, "schemacache_#{Process.pid}.yml")
  pool.schema_cache.dump_to(file)
  dump = YAML.unsafe_load_file(file)
  columns = dump.instance_variable_get(:@columns)
  names = columns.transform_values { |cols| cols.map(&:name) }
  { tables: names.keys.sort, columns: names }
ensure
  File.delete(file) if file && File.exist?(file)
end

STEPS["K06"] = lambda do
  file = File.join(Dir.tmpdir, "schemacache_load_#{Process.pid}.yml")
  %w[items extras legacies].each { |t| pool.schema_cache.columns_hash(t) }
  pool.schema_cache.dump_to(file)
  schema_statements = 0
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    schema_statements += 1 if payload[:name] == "SCHEMA" && payload[:sql] !~ /schema_migrations|ar_internal_metadata/
  end
  begin
    original = pool.schema_reflection
    pool.schema_reflection = ActiveRecord::ConnectionAdapters::SchemaReflection.new(file)
    names = pool.schema_cache.columns_hash("items").keys
    loaded = schema_statements
    pool.schema_reflection = ActiveRecord::ConnectionAdapters::SchemaReflection.new(nil)
    schema_statements = 0
    pool.schema_cache.columns_hash("items")
    { statements: loaded, names: names, unloaded_reads: schema_statements.positive? }
  ensure
    pool.schema_reflection = original
    ActiveSupport::Notifications.unsubscribe(sub)
    File.delete(file) if File.exist?(file)
  end
end

STEPS["K07"] = lambda do
  insert = nil
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    insert ||= payload[:sql] if payload[:sql].to_s.start_with?("INSERT")
  end
  made = Legacy.create!(name: "fresh")
  ActiveSupport::Notifications.unsubscribe(sub)
  columns = insert.split("(", 2)[1].split(")", 2)[0].delete('"')
  secret = Legacy.connection.select_value("SELECT secret FROM legacies WHERE id = #{made.id}")
  { names: Legacy.column_names, ignored: Legacy.ignored_columns, sql: Legacy.all.to_sql,
    insert_columns: columns, secret_after_create: secret }
end

STEPS["K08"] = lambda do
  Item.reset_column_information
  # The twin's Loco model has the columns it was declared with: id, name, qty.
  declared = %w[id name qty]
  { new: Item.new.attribute_names & declared, loaded: Item.find(1).attribute_names & declared,
    narrowed: Item.select(:id, :name).order(:id).first.attribute_names }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
