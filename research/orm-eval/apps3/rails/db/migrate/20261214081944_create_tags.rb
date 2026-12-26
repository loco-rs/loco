class CreateTags < ActiveRecord::Migration[8.1]
  def change
    create_table :tags do |t|
      t.string :name, null: false

      t.timestamps
    end
    add_index :tags, :name, unique: true

    create_join_table :posts, :tags do |t|
      t.index [:post_id, :tag_id], unique: true
    end
  end
end
