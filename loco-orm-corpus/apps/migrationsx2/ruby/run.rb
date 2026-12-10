# Schema changes, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [N01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the baseline; the steps run Rails migrations on it.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord::Migration.verbose = false

ON_PG = path.start_with?("postgres")

def apply(klass = nil, &blk)
  klass ||= Class.new(ActiveRecord::Migration[8.1]) { define_method(:change, &blk) }
  klass.new.migrate(:up)
  ActiveRecord::Base.connection.schema_cache.clear!
  klass
end

def rollback(klass)
  klass.new.migrate(:down)
  ActiveRecord::Base.connection.schema_cache.clear!
end

def rows(sql) = ActiveRecord::Base.connection.select_rows(sql).map { |r| r.map { |c| c.nil? ? "" : c.to_s } }

def check_clauses(sql)
  flat = sql.split.join(" ")
  out = []
  rest = flat
  while (at = rest.index("CHECK ("))
    words = rest[0...at].rstrip.split(" ")
    named = words[-2] == "CONSTRAINT" && !words[-1].delete('"').start_with?("loco_")
    start = at + "CHECK ".length
    depth = 0
    stop = start
    rest[start..].each_char.with_index do |ch, i|
      if ch == "("
        depth += 1
      elsif ch == ")"
        depth -= 1
        if depth.zero?
          stop = start + i + 1
          break
        end
      end
    end
    out << rest[start...stop] if named
    rest = rest[stop..]
  end
  out
end

def dump(table)
  if ON_PG
    cols = rows("SELECT column_name, data_type, COALESCE(character_maximum_length::text, '~'), is_nullable, COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = 'public' AND table_name = '#{table}' ORDER BY ordinal_position")
    idx = rows("SELECT indexname, indexdef FROM pg_indexes WHERE schemaname = 'public' AND tablename = '#{table}' AND indexname NOT LIKE '%_pkey' ORDER BY indexname")
    cons = rows("SELECT conname, contype::text, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'public.#{table}'::regclass AND contype IN ('f', 'c') ORDER BY conname")
    comments = rows("SELECT COALESCE(a.attname, '~'), COALESCE(col_description(c.oid, a.attnum), '~') FROM pg_class c LEFT JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped WHERE c.oid = 'public.#{table}'::regclass UNION ALL SELECT '(table)', COALESCE(obj_description('public.#{table}'::regclass, 'pg_class'), '~') UNION ALL SELECT i.indexname, COALESCE(obj_description(('public.' || i.indexname)::regclass, 'pg_class'), '~') FROM pg_indexes i WHERE i.schemaname = 'public' AND i.tablename = '#{table}' AND i.indexname NOT LIKE '%_pkey' ORDER BY 1")
    { "table" => table, "cols" => cols, "idx" => idx, "cons" => cons, "comments" => comments }
  else
    cols = rows("SELECT name, lower(type), CAST(\"notnull\" AS TEXT), COALESCE(dflt_value, '~'), CAST(pk AS TEXT) FROM pragma_table_info('#{table}') ORDER BY cid")
    idx = rows("SELECT il.name, CAST(il.\"unique\" AS TEXT), CAST(il.partial AS TEXT), COALESCE((SELECT group_concat(name, ',') FROM (SELECT name FROM pragma_index_info(il.name) ORDER BY seqno)), '') FROM pragma_index_list('#{table}') il WHERE il.origin = 'c' ORDER BY il.name")
    fks = rows("SELECT \"from\", \"table\", COALESCE(\"to\", '~'), on_delete, on_update FROM pragma_foreign_key_list('#{table}') ORDER BY \"from\"")
    sql = rows("SELECT sql FROM sqlite_master WHERE name = '#{table}'")
    { "table" => table, "cols" => cols, "idx" => idx, "fks" => fks, "checks" => sql.flat_map { |(s)| check_clauses(s) } }
  end
end

STEPS = {}

STEPS["N01"] = lambda do
  apply do
    change_table :people, bulk: true do |t|
      t.string :nick, limit: 20
      t.integer :rank, default: 0, null: false
      t.remove :bio
      t.change_default :active, from: nil, to: true
    end
  end
  dump("people")
end

STEPS["N02"] = -> { apply { rename_index :people, "index_people_on_email", "idx_email" }; dump("people") }

STEPS["N03"] = lambda do
  next "pg only" unless ON_PG
  apply { add_index :people, :name, algorithm: :concurrently }
  dump("people")
end

STEPS["N04"] = lambda do
  once = Class.new(ActiveRecord::Migration[8.1]) do
    def change
      add_index :people, :age, if_not_exists: true
      add_column :people, :city, :string, limit: 30, if_not_exists: true
      add_check_constraint :people, "age < 200", name: "age_cap", if_not_exists: true
      create_table(:tags, id: false, if_not_exists: true) { |t| t.string :label, limit: 10 }
    end
  end
  apply(once)
  apply(once)
  apply do
    remove_index :people, :age, if_exists: true
    remove_index :people, :age, if_exists: true
    remove_column :people, :city, if_exists: true
    remove_column :people, :city, if_exists: true
    remove_check_constraint :people, "age < 200", name: "age_cap", if_exists: true
    drop_table :tags, if_exists: true
    drop_table :tags, if_exists: true
  end
  tags = rows(ON_PG ? "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'tags'" : "SELECT count(*) FROM sqlite_master WHERE name = 'tags'")
  { "people" => dump("people"), "tags_tables" => tags.map { |(n)| [n.to_i] } }
end

STEPS["N05"] = lambda do
  apply do
    add_column :people, :zip, :string, limit: 10, comment: "postal code"
    add_index :people, :zip, name: "idx_zip", comment: "by zip"
  end
  dump("people")
end

STEPS["N08"] = lambda do
  raised = false
  begin
    apply do
      change_column_comment :people, :name, from: nil, to: "full name"
      change_table_comment :people, from: nil, to: "who"
    end
  rescue NotImplementedError
    raised = true
  end
  ON_PG ? dump("people") : { "raised" => raised, "people" => dump("people") }
end

STEPS["N06"] = lambda do
  klass = Class.new(ActiveRecord::Migration[8.1]) do
    def change
      reversible do |dir|
        dir.up do
          add_column :people, :tier, :integer, default: 1, null: false
          execute "UPDATE people SET tier = 2 WHERE age > 40"
        end
        dir.down { remove_column :people, :tier }
      end
    end
  end
  apply(klass)
  up = dump("people")
  tiers = rows("SELECT name, tier FROM people ORDER BY id").map { |n, t| [n, t.to_i] }
  rollback(klass)
  { "up" => up, "tiers" => tiers, "down" => dump("people") }
end

EARLIER = Class.new(ActiveRecord::Migration[8.1]) do
  def change
    add_column :people, :badge, :string, limit: 8
    add_index :people, :badge
  end
end

STEPS["N07"] = lambda do
  apply(EARLIER)
  added = dump("people")
  apply { revert EARLIER }
  { "added" => added, "reverted" => dump("people") }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
