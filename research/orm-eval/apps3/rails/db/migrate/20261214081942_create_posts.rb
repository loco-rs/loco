class CreatePosts < ActiveRecord::Migration[8.1]
  def change
    create_table :posts do |t|
      t.references :author, null: false, foreign_key: { to_table: :users }
      t.string :title, null: false
      t.string :slug, null: false
      t.text :body, null: false
      t.datetime :published_at, index: true
      t.integer :comments_count, null: false, default: 0

      t.timestamps
    end
    add_index :posts, :slug, unique: true
  end
end
