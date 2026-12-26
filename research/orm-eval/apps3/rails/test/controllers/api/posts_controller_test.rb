require "test_helper"

class Api::PostsControllerTest < ActionDispatch::IntegrationTest
  def json = response.parsed_body

  test "index_lists_published_newest_first_with_author_tags_and_comment_count" do
    author = create_user(name: "Ann")
    old = create_post(author:, title: "Old", published_at: 2.days.ago)
    new = create_post(author:, title: "New", published_at: 1.day.ago)
    create_post(author:, title: "Draft")
    new.tags << [Tag.create!(name: "ruby"), Tag.create!(name: "api")]
    new.comments.create!(author:, body: "Nice")

    get "/api/posts"

    assert_response :ok
    assert_equal %w[New Old], json["data"].map { _1["title"] }
    first = json["data"].first
    assert_equal({ "id" => author.id, "name" => "Ann" }, first["author"])
    assert_equal %w[api ruby], first["tags"]
    assert_equal 1, first["comments_count"]
    assert_equal new.slug, first["slug"]
    assert_equal new.published_at.iso8601, first["published_at"]
    assert_equal({ "page" => 1, "per_page" => 20, "total" => 2, "total_pages" => 1 }, json["meta"])
  end

  test "index_paginates" do
    5.times { |i| create_post(title: "Post #{i}", published_at: (i + 1).hours.ago) }

    get "/api/posts", params: { page: 2, per_page: 2 }

    assert_equal %w[Post\ 2 Post\ 3], json["data"].map { _1["title"] }
    assert_equal({ "page" => 2, "per_page" => 2, "total" => 5, "total_pages" => 3 }, json["meta"])
  end

  test "index_filters_by_tag" do
    rust = create_post(title: "Rust post", published_at: 1.hour.ago)
    rust.tags << Tag.create!(name: "rust")
    create_post(title: "Other", published_at: 1.hour.ago)

    get "/api/posts", params: { tag: "rust" }

    assert_equal ["Rust post"], json["data"].map { _1["title"] }
    assert_equal 1, json["meta"]["total"]
  end

  test "show_returns_post_with_comments" do
    post = create_post(title: "Draft one")
    bob = create_user(name: "Bob")
    first = post.comments.create!(author: bob, body: "First")
    post.comments.create!(author: post.author, body: "Second")

    get "/api/posts/#{post.id}"

    assert_response :ok
    assert_equal "Draft one", json["data"]["title"]
    assert_nil json["data"]["published_at"]
    assert_equal %w[First Second], json["data"]["comments"].map { _1["body"] }
    assert_equal({ "id" => first.id, "body" => "First", "author" => { "id" => bob.id, "name" => "Bob" } },
                 json["data"]["comments"].first)
  end

  test "show_missing_is_404" do
    get "/api/posts/0"

    assert_response :not_found
    assert_equal({ "error" => "not found" }, json)
  end

  test "create_makes_post_with_slug_and_tags" do
    author = create_user

    post "/api/posts", params: { title: "Hello, World!", content: "Body", author_id: author.id,
                                 tags: %w[rust web], publish: true }, as: :json

    assert_response :created
    assert_equal "hello-world", json["data"]["slug"]
    assert_equal %w[rust web], json["data"]["tags"]
    assert_not_nil json["data"]["published_at"]
    assert_equal 1, Post.published.count
    assert_equal 2, Tag.count
  end

  test "create_invalid_is_422_and_persists_nothing" do
    author = create_user

    post "/api/posts", params: { title: "", content: "Body", author_id: author.id, tags: ["ok"] }, as: :json

    assert_response :unprocessable_content
    assert_includes json["errors"].keys, "title"
    assert_equal 0, Post.count
    assert_equal 0, Tag.count
  end

  test "update_changes_title_and_content" do
    post = create_post(title: "Before")

    patch "/api/posts/#{post.id}", params: { title: "After", content: "New content" }, as: :json

    assert_response :ok
    assert_equal "After", json["data"]["title"]
    assert_equal "New content", post.reload.content
  end

  test "delete_removes_post_and_comments" do
    post = create_post
    post.comments.create!(author: post.author, body: "bye")

    delete "/api/posts/#{post.id}"

    assert_response :no_content
    assert_equal 0, Post.count
    assert_equal 0, Comment.count
  end
end
