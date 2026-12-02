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

def connect(path)
  File.delete(*Dir["#{path}*"])
  ActiveRecord::Base.establish_connection(
    adapter: "sqlite3", database: path,
    pragmas: { journal_mode: "wal", synchronous: "normal" }
  )
end
