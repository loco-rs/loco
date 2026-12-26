require "test_helper"

class Api::CommentsControllerTest < ActionDispatch::IntegrationTest
  test "comment_create_bumps_comments_count" do
    post = create_post
    bob = create_user(name: "Bob")

    post "/api/posts/#{post.id}/comments", params: { author_id: bob.id, body: "Hi" }, as: :json

    assert_response :created
    assert_equal "Hi", response.parsed_body.dig("data", "body")
    assert_equal({ "id" => bob.id, "name" => "Bob" }, response.parsed_body.dig("data", "author"))
    assert_equal 1, post.reload.comments_count
  end

  test "comment_create_on_missing_post_is_404" do
    post "/api/posts/0/comments", params: { author_id: create_user.id, body: "Hi" }, as: :json

    assert_response :not_found
  end
end
