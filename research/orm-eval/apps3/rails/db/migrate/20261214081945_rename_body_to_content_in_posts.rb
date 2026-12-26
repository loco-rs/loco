class RenameBodyToContentInPosts < ActiveRecord::Migration[8.1]
  def change
    rename_column :posts, :body, :content
  end
end
