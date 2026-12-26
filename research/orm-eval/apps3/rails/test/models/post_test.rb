require "test_helper"

class PostTest < ActiveSupport::TestCase
  test "post_requires_title_content_and_limits_title_length" do
    author = create_user
    post = Post.new(author:, title: "", content: "")
    assert_not post.valid?
    assert post.errors.of_kind?(:title, :blank)
    assert post.errors.of_kind?(:content, :blank)

    assert_not Post.new(author:, title: "a" * 201, content: "x").valid?
    assert Post.new(author:, title: "a" * 200, content: "x").valid?
  end

  test "post_slug_is_generated_from_title_and_must_be_unique" do
    author = create_user
    post = Post.create!(author:, title: "Hello, World!", content: "x")
    assert_equal "hello-world", post.slug

    duplicate = Post.new(author:, title: "Other", slug: "hello-world", content: "x")
    assert_not duplicate.valid?
    assert duplicate.errors.of_kind?(:slug, :taken)

    assert_equal "custom", Post.create!(author:, title: "Anything", slug: "custom", content: "x").slug
  end

  test "published_scope_excludes_drafts_and_future_posts" do
    live = create_post(published_at: 1.hour.ago)
    create_post(published_at: nil)
    create_post(published_at: 1.hour.from_now)

    assert_equal [live], Post.published.to_a
  end

  test "recent_scope_orders_newest_first" do
    oldest = create_post(published_at: 3.days.ago)
    newest = create_post(published_at: 1.day.ago)
    middle = create_post(published_at: 2.days.ago)
    same_time_as_newest = create_post(published_at: newest.published_at)

    assert_equal [same_time_as_newest, newest, middle, oldest], Post.recent.to_a
  end

  test "tags_attach_to_posts_and_tagged_scope_finds_them" do
    rust = Tag.create!(name: "rust")
    ruby = Tag.create!(name: "ruby")
    both = create_post
    both.tags << [rust, ruby]
    only_ruby = create_post
    only_ruby.tags << ruby
    create_post

    assert_equal [both], Post.tagged("rust").to_a
    assert_equal [both, only_ruby].sort_by(&:id), Post.tagged("ruby").sort_by(&:id)
    assert_empty Post.tagged("nope")
  end

  test "feed_loads_authors_and_tags_and_paginates" do
    rust = Tag.create!(name: "rust")
    posts = 5.times.map do |i|
      create_post(title: "Post #{i}", published_at: (i + 1).hours.ago).tap { |p| p.tags << rust }
    end
    create_post(published_at: nil)

    page, total = Post.feed(2, 2)

    assert_equal 5, total
    assert_equal posts[2..3], page.to_a
    assert_no_queries do
      page.each { |post| [post.author.name, post.tags.map(&:name)] }
    end

    _, tagged_total = Post.feed(1, 2, "rust")
    assert_equal 5, tagged_total
    assert_equal 0, Post.feed(1, 2, "nope").last
  end

  test "create_with_tags_rolls_back_everything_on_failure" do
    post = Post.create_with_tags({ author: create_user, title: "T", content: "C" }, ["fine", "x" * 31])

    assert_not post.persisted?
    assert_not post.errors.empty?
    assert_equal 0, Post.count
    assert_equal 0, Tag.count

    ok = Post.create_with_tags({ author: create_user, title: "T", content: "C" }, %w[fine fine other])
    assert ok.persisted?
    assert_equal %w[fine other], ok.tags.map(&:name).sort
  end

  test "destroying_a_post_destroys_its_comments" do
    post = create_post
    2.times { post.comments.create!(author: post.author, body: "hi") }

    assert_difference -> { Comment.count }, -2 do
      post.destroy
    end
  end
end
