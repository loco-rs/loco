# Schema changes, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [M01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the baseline; the steps run Rails migrations on it.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord::Migration.verbose = false

PG = !path.start_with?("sqlite") && path.start_with?("postgres")

def apply(&blk)
  klass = Class.new(ActiveRecord::Migration[8.1]) { define_method(:change, &blk) }
  klass.new.migrate(:up)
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
  if PG
    cols = rows("SELECT column_name, data_type, COALESCE(character_maximum_length::text, '~'), is_nullable, COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = 'public' AND table_name = '#{table}' ORDER BY ordinal_position")
    idx = rows("SELECT indexname, indexdef FROM pg_indexes WHERE schemaname = 'public' AND tablename = '#{table}' AND indexname NOT LIKE '%_pkey' ORDER BY indexname")
    cons = rows("SELECT conname, contype::text, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'public.#{table}'::regclass AND contype IN ('f', 'c') ORDER BY conname")
    { "table" => table, "cols" => cols, "idx" => idx, "cons" => cons }
  else
    cols = rows("SELECT name, lower(type), CAST(\"notnull\" AS TEXT), COALESCE(dflt_value, '~'), CAST(pk AS TEXT) FROM pragma_table_info('#{table}') ORDER BY cid")
    idx = rows("SELECT il.name, CAST(il.\"unique\" AS TEXT), CAST(il.partial AS TEXT), COALESCE((SELECT group_concat(name, ',') FROM (SELECT name FROM pragma_index_info(il.name) ORDER BY seqno)), '') FROM pragma_index_list('#{table}') il WHERE il.origin = 'c' ORDER BY il.name")
    fks = rows("SELECT \"from\", \"table\", COALESCE(\"to\", '~'), on_delete, on_update FROM pragma_foreign_key_list('#{table}') ORDER BY \"from\"")
    sql = rows("SELECT sql FROM sqlite_master WHERE name = '#{table}'")
    { "table" => table, "cols" => cols, "idx" => idx, "fks" => fks, "checks" => sql.flat_map { |(s)| check_clauses(s) } }
  end
end

STEPS = {}

STEPS["M01"] = -> { apply { change_column :people, :name, :string, limit: 80, null: false }; dump("people") }
STEPS["M02"] = -> { apply { change_column :people, :age, :bigint, null: true }; dump("people") }
STEPS["M03"] = -> { apply { change_column_null :people, :age, false, 0 }; dump("people") }
STEPS["M04"] = -> { apply { change_column_default :people, :age, from: nil, to: 18 }; dump("people") }
STEPS["M05"] = -> { apply { rename_column :people, :email, :mail }; dump("people") }
STEPS["M06"] = -> { apply { add_reference :posts, :author, type: :integer, foreign_key: { to_table: :people } }; dump("posts") }
STEPS["M07"] = -> { apply { add_reference :posts, :commentable, type: :integer, polymorphic: true, index: true }; dump("posts") }
STEPS["M08"] = -> { apply { remove_reference :posts, :person }; dump("posts") }
STEPS["M09"] = -> { apply { add_check_constraint :people, "age >= 0", name: "age_nonneg" }; dump("people") }
STEPS["M10"] = -> { apply { create_join_table :people, :tags }; dump("people_tags") }

STEPS["M11"] = lambda do
  apply { add_column :people, :nick, :string, limit: 20 }
  added = dump("people")
  apply { revert { add_column :people, :nick, :string, limit: 20 } }
  { "added" => added, "reverted" => dump("people") }
end

STEPS["M12"] = lambda do
  apply do
    add_index :people, [:name, :age], unique: true, where: "age > 0", name: "uniq_name_age"
    remove_index :people, :mail
  end
  dump("people")
end

STEPS["M13"] = lambda do
  apply do
    add_column :people, :score, :integer, default: 5, null: false
    remove_column :people, :bio
  end
  dump("people")
end

STEPS["M14"] = -> { apply { add_timestamps :posts, null: true }; dump("posts") }

STEPS["M15"] = lambda do
  apply do
    create_table :notes, if_not_exists: true, id: false do |t|
      t.string :body, limit: 30
    end
    drop_table :ghosts, if_exists: true
  end
  apply do
    create_table :notes, if_not_exists: true, id: false do |t|
      t.string :body, limit: 30
    end
  end
  dump("notes")
end

STEPS["M16"] = -> { apply { rename_table :posts, :articles }; dump("articles") }

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
