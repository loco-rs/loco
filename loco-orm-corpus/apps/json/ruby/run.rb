# Json corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Author < ActiveRecord::Base
  has_many :posts
  has_many :comments

  def display_name = "#{name} <#{email || '-'}>"
end

class Post < ActiveRecord::Base
  belongs_to :author, optional: true
  has_many :comments

  def word_count = body.to_s.split.size
  def shout = title.upcase
end

class Comment < ActiveRecord::Base
  belongs_to :post
  belongs_to :author, optional: true

  def loud = body.upcase
  def score_or_zero = score || 0
end

class PostDoc < ActiveRecord::Base
  self.table_name = "post_docs"
  self.primary_key = "post_id"
end

STEPS = {}

# `to_json` text parsed back, as the Loco side prints it.
def js(rec, **opts) = JSON.parse(rec.to_json(**opts))

STEPS["J01"] = lambda do
  { posts: Post.order(:id).map { |p| js(p) }, authors: Author.order(:id).map { |a| js(a) } }
end

STEPS["J02"] = lambda do
  post = Post.find(1)
  { only: js(post, only: %i[id title]),
    except: js(post, except: %i[body meta]),
    both: js(post, only: %i[id title], except: [:title]) }
end

STEPS["J03"] = lambda do
  { post: js(Post.find(1), only: [:id], methods: %i[word_count shout]),
    nil_body: js(Post.find(4), only: [:id], methods: [:word_count]) }
end

STEPS["J04"] = lambda do
  js(Post.includes(:author, :comments).find(1),
     only: %i[id title],
     include: { author: { only: %i[name karma] }, comments: { except: [:post_id] } })
end

STEPS["J05"] = lambda do
  js(Author.includes(posts: :comments).find(1),
     only: %i[id name],
     include: { posts: { only: %i[id title], include: { comments: { only: [:body] } } } })
end

STEPS["J06"] = lambda do
  orphan = Post.includes(:author, :comments).find(4)
  quiet = Author.includes(:posts).find(4)
  { orphan: js(orphan, only: %i[id body price],
                       include: { author: { only: [:name] }, comments: { only: [:id] } }),
    no_posts: js(quiet, only: %i[email bio], include: { posts: { only: [:id] } }),
    bo: js(Author.find(2)),
    comment: js(Comment.find(2)) }
end

STEPS["J07"] = lambda do
  docs = [
    { "k" => "v", "n" => [1, 2.5, nil, true], "nested" => { "a" => { "b" => [] } } },
    [1, "two", { "three" => 3 }],
    nil,
    { "uni" => "ü✓\u{1F600}", "big" => 9_007_199_254_740_993, "esc" => "q\"\\/\n" },
    "a bare string",
    42,
  ]
  out = docs.map do |d|
    # A Ruby nil in a json column is SQL NULL; the document `null` is written as text.
    p = Post.create!(title: "doc", meta: d.nil? ? {} : d, created_at: NOW)
    Post.connection.execute("UPDATE posts SET meta = 'null' WHERE id = #{p.id}") if d.nil?
    { in: d, out: js(Post.find(p.id), only: [:meta]) }
  end
  p = Post.find(2)
  p.update!(meta: { "replaced" => true })
  { round_trip: out, updated: js(p, only: [:meta]) }
end

STEPS["J08"] = lambda do
  posts = Post.order(:id).limit(2).to_a
  { root: js(posts[0], only: [:id], root: true),
    list: JSON.parse(posts.to_json(only: %i[id title])),
    list_root: JSON.parse(posts.to_json(only: %i[id title], root: true)) }
end

STEPS["J09"] = lambda do
  JSON.parse(Author.includes(:posts).order(:id).to_json(
    only: [:name], include: { posts: { only: %i[title published] } }))
end

STEPS["J10"] = lambda do
  js(Post.includes(:comments).find(1),
     except: %i[body meta created_at],
     include: { comments: { except: %i[body post_id] } })
end

STEPS["J11"] = lambda do
  next({ skipped: "postgres-only" }) unless IS_PG
  doc = { "a" => 1, "b" => [true, nil, { "c" => "d" }], "z" => { "y" => { "x" => 0.5 } } }
  PostDoc.create!(post_id: 1, doc: doc)
  { in: doc, out: js(PostDoc.find(1)) }
end

STEPS["J12"] = lambda do
  js(Post.includes(:author, :comments).find(1),
     only: [:id],
     include: { author: { only: [:name], methods: [:display_name] },
                comments: { only: [:id], methods: %i[loud score_or_zero] } })
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
