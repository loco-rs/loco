# Migrations, ActiveRecord side (D1854). `ruby run.rb <db> [R01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "stringio"
require "json"
require "time"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

ActiveRecord::Migration.verbose = false
V = ActiveRecord::Migration[8.1]

class M01 < V
  def change
    create_table :accounts do |t|
      t.string :name, limit: 40, null: false
      t.string :email
      t.text :bio
      t.integer :age, default: 0
      t.bigint :big
      t.float :ratio
      t.decimal :balance, precision: 10, scale: 2, default: 0
      t.boolean :active, default: true, null: false
      t.date :born_on
      t.datetime :seen_at
      t.time :alarm
      t.binary :avatar
      t.json :prefs
      t.timestamps
    end
  end
end

class M02 < V
  def change
    create_table :posts do |t|
      t.references :account, null: false, foreign_key: { on_delete: :cascade }
      t.string :title, null: false
      t.text :body
      t.integer :views, default: 0, null: false
      t.check_constraint "views >= 0", name: "posts_views_nonneg"
      t.timestamps
    end
  end
end

class M03 < V
  def change
    create_table :tags do |t|
      t.string :name, null: false
      t.index :name, unique: true
    end
    create_table :posts_tags, id: false do |t|
      t.bigint :post_id, null: false
      t.bigint :tag_id, null: false
      t.index [:post_id, :tag_id], unique: true
    end
  end
end

class M04 < V
  def change
    add_column :accounts, :nickname, :string, limit: 20
    add_column :accounts, :score, :integer, default: 5, null: false
    remove_column :accounts, :bio, :text
  end
end

class M05 < V
  def change = rename_column(:accounts, :nickname, :handle)
end

class M06 < V
  def change = rename_table(:tags, :labels)
end

class M07 < V
  def change
    add_index :posts, [:account_id, :title], unique: true
    add_index :posts, :title, where: "views > 0", name: "index_posts_on_title_active"
    add_index :accounts, "lower(email)", name: "idx_accounts_lower_email"
  end
end

class M08 < V
  def change = remove_index(:posts, :title, name: "index_posts_on_title_active", where: "views > 0")
end

class M09 < V
  def change
    add_foreign_key :posts_tags, :posts, column: :post_id, on_delete: :cascade
    add_foreign_key :posts_tags, :labels, column: :tag_id, on_delete: :restrict
  end
end

class M10 < V
  def change = add_check_constraint(:accounts, "age >= 0", name: "accounts_age_nonneg")
end

class M11 < V
  def change
    change_column_default :accounts, :score, from: 5, to: 7
    change_column_null :accounts, :name, true
    change_column_default :posts, :views, from: 0, to: nil
  end
end

class M12 < V
  def up
    change_column :accounts, :handle, :string, limit: 60
    change_column_null :posts, :body, false, ""
  end

  def down
    change_column_null :posts, :body, true
    change_column :accounts, :handle, :string, limit: 20
  end
end

class M13 < V
  def change
    change_column_null :posts, :account_id, true
    remove_foreign_key :posts, :accounts, column: :account_id, on_delete: :cascade
    add_foreign_key :posts, :accounts, column: :account_id, on_delete: :nullify
  end
end

class M14 < V
  def change
    create_table :comments do |t|
      t.references :post, null: false, foreign_key: true
      t.references :author, polymorphic: true
      t.text :body
      t.timestamps
    end
  end
end

class M15 < V
  def change
    drop_table :posts_tags do |t|
      t.bigint :post_id, null: false
      t.bigint :tag_id, null: false
      t.index [:post_id, :tag_id], unique: true
    end
    create_table :audits, if_not_exists: true do |t|
      t.string :action
      t.integer :n, default: 1
    end
    rename_column :posts, :title, :headline
  end
end

MIGRATIONS = [M01, M02, M03, M04, M05, M06, M07, M08, M09, M10, M11, M12, M13, M14, M15].freeze

def conn = ActiveRecord::Base.connection

def norm(sql) = sql.to_s.downcase.delete('"`').split.join(" ")

def lines(sql) = conn.select_rows(sql).map { |r| r[0] }

def introspect
  pg = IS_PG
  tables = if pg
    lines("SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' AND table_name NOT IN ('schema_migrations', 'ar_internal_metadata') ORDER BY 1")
  else
    lines("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT IN ('schema_migrations', 'ar_internal_metadata') ORDER BY name")
  end
  tables.to_h do |t|
    v = if pg
      { cols: lines("SELECT column_name || '|' || data_type || '|' || COALESCE(CAST(character_maximum_length AS TEXT), '~') || '|' || COALESCE(CAST(numeric_precision AS TEXT), '~') || '|' || COALESCE(CAST(numeric_scale AS TEXT), '~') || '|' || COALESCE(CAST(datetime_precision AS TEXT), '~') || '|' || is_nullable || '|' || COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = 'public' AND table_name = '#{t}' ORDER BY ordinal_position"),
        idx: lines("SELECT indexname || '|' || indexdef FROM pg_indexes WHERE schemaname = 'public' AND tablename = '#{t}' ORDER BY indexname"),
        cons: lines("SELECT conname || '|' || CAST(contype AS TEXT) || '|' || pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = ('public.' || '#{t}')::regclass ORDER BY conname") }
    else
      { cols: lines("SELECT CAST(cid AS TEXT) || '|' || name || '|' || lower(type) || '|' || CAST(\"notnull\" AS TEXT) || '|' || COALESCE(dflt_value, '~') || '|' || CAST(pk AS TEXT) FROM pragma_table_info('#{t}') ORDER BY cid"),
        idx: lines("SELECT il.name || '|' || CAST(il.\"unique\" AS TEXT) || '|' || CAST(il.partial AS TEXT) || '|' || il.origin || '|' || COALESCE((SELECT sql FROM sqlite_master WHERE name = il.name), '~') FROM pragma_index_list('#{t}') il ORDER BY il.name").map { |l| norm(l) },
        fk: lines("SELECT \"table\" || '|' || \"from\" || '|' || COALESCE(\"to\", '~') || '|' || on_update || '|' || on_delete FROM pragma_foreign_key_list('#{t}') ORDER BY \"from\", \"table\""),
        sql: lines("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = '#{t}'").map { |l| norm(l) } }
    end
    [t, v]
  end
end

STEPS = {}

(1..15).each do |n|
  STEPS[format("M%02d", n)] = lambda do
    MIGRATIONS[n - 1].new.migrate(:up)
    introspect
  end
end

STEPS["M16"] = lambda do
  M14.new.migrate(:down)
  down = introspect
  M14.new.migrate(:up)
  { down: down, up: introspect }
end

# Dump the schema (schema.rb), empty the database, load the dump, read the schema again.
STEPS["M17"] = lambda do
  io = StringIO.new
  ActiveRecord::SchemaDumper.dump(ActiveRecord::Base.connection_pool, io)
  conn.execute("PRAGMA foreign_keys = OFF") unless IS_PG
  (conn.tables - %w[schema_migrations ar_internal_metadata]).each { |t| conn.drop_table(t, force: :cascade) }
  conn.execute("PRAGMA foreign_keys = ON") unless IS_PG
  eval(io.string) # rubocop:disable Security/Eval
  introspect
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
