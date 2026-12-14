require "active_record"

class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end

class User < ApplicationRecord
  has_many :posts, dependent: :destroy
end

class Post < ApplicationRecord
  belongs_to :user
end

class CreateSchema < ActiveRecord::Migration[8.1]
  def change
    create_table :users do |t|
      t.string :email, null: false, index: { unique: true }
      t.string :name, null: false
      t.datetime :created_at, null: false
    end
    create_table :posts do |t|
      t.references :user, null: false, foreign_key: true
      t.string :title, null: false
      t.text :body
      t.integer :votes, null: false, default: 0
      t.datetime :published_at
      t.timestamps
    end
  end
end

# bench2: BENCH_BACKEND=sqlite|postgres. Pool of 32 for every stack (matters for the concurrent scenario only).
def connect(path)
  if ENV["BENCH_BACKEND"] == "postgres"
    ActiveRecord::Base.establish_connection(url: ENV.fetch("BENCH_PG_URL").sub(/\Apostgres(ql)?:/, "postgresql:"), pool: 32)
    c = ActiveRecord::Base.connection
    c.drop_table :posts, if_exists: true
    c.drop_table :users, if_exists: true
    c.drop_table :schema_migrations, if_exists: true
    c.drop_table :ar_internal_metadata, if_exists: true
    return
  end
  File.delete(*Dir["#{path}*"])
  ActiveRecord::Base.establish_connection(
    adapter: "sqlite3", database: path, pool: 32,
    pragmas: { journal_mode: "wal", synchronous: "normal" }
  )
end
