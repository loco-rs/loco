require "test_helper"

class MigrationTest < ActiveSupport::TestCase
  self.use_transactional_tests = false

  RENAME_VERSION = 20261214081945

  test "migration_renames_body_to_content_and_is_reversible" do
    context = ActiveRecord::Base.connection_pool.migration_context
    columns = -> { Post.reset_column_information; Post.column_names }
    assert_includes columns.call, "content"

    context.run(:down, RENAME_VERSION)
    assert_includes columns.call, "body"
    assert_not_includes columns.call, "content"
  ensure
    context.run(:up, RENAME_VERSION)
    assert_includes columns.call, "content"
    assert_not_includes columns.call, "body"
  end
end
