require "active_record"

class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end

class User < ApplicationRecord
  has_many :posts, dependent: :destroy
  has_many :images, as: :imageable
end

class Post < ApplicationRecord
  belongs_to :user
  has_many :comments
  has_many :taggings
  has_many :tags, through: :taggings
  has_many :images, as: :imageable
  scope :popular, -> { where("votes >= 5") }
end

class Comment < ApplicationRecord
  belongs_to :post
end

class Tag < ApplicationRecord
end

class Tagging < ApplicationRecord
  belongs_to :post
  belongs_to :tag
end

class Image < ApplicationRecord
  belongs_to :imageable, polymorphic: true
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

# Broader ops (BENCH_MODE=extra): same tables and seed as every other stack (loco-orm/src/lib.rs EXTRA_*).
class ExtraSchema < ActiveRecord::Migration[8.1]
  def change
    create_table :comments do |t|
      t.references :post, null: false, foreign_key: true
      t.text :body, null: false
      t.datetime :created_at, null: false
    end
    create_table :tags do |t|
      t.string :name, null: false
    end
    create_table :taggings do |t|
      t.references :post, null: false, foreign_key: true
      t.references :tag, null: false, foreign_key: true
    end
    create_table :images do |t|
      t.string :url, null: false
      t.string :imageable_type, null: false
      t.bigint :imageable_id, null: false
      t.index %i[imageable_type imageable_id]
    end
  end
end

EXTRA_SEED = [
  "INSERT INTO comments (post_id, body, created_at) SELECT p.id, 'comment', '2024-01-01 00:00:00' FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3) k WHERE p.id <= 1000",
  "INSERT INTO tags (name) VALUES ('t1'),('t2'),('t3'),('t4'),('t5'),('t6'),('t7'),('t8'),('t9'),('t10'),('t11'),('t12'),('t13'),('t14'),('t15'),('t16'),('t17'),('t18'),('t19'),('t20')",
  "INSERT INTO taggings (post_id, tag_id) SELECT p.id, ((p.id * 2 + k.n) % 20) + 1 FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2) k WHERE p.id <= 1000",
  "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'u.png', 'User', id FROM users WHERE id <= 50",
  "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'p.png', 'Post', id FROM posts WHERE id <= 50"
].freeze

# bench2: BENCH_BACKEND=sqlite|postgres. Pool of 32 for every stack (matters for the concurrent scenario only).
def connect(path)
  if ENV["BENCH_BACKEND"] == "postgres"
    ActiveRecord::Base.establish_connection(url: ENV.fetch("BENCH_PG_URL").sub(/\Apostgres(ql)?:/, "postgresql:"), pool: 32)
    c = ActiveRecord::Base.connection
    %i[images taggings tags comments].each { |t| c.drop_table t, if_exists: true }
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
