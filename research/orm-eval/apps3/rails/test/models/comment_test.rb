require "test_helper"

class CommentTest < ActiveSupport::TestCase
  test "comment_counter_cache_follows_create_and_destroy" do
    post = create_post
    assert_equal 0, post.reload.comments_count

    first = post.comments.create!(author: post.author, body: "One")
    post.comments.create!(author: post.author, body: "Two")
    assert_equal 2, post.reload.comments_count

    first.destroy
    assert_equal 1, post.reload.comments_count
  end
end
