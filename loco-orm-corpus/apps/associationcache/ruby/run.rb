# associationcache, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :posts
end
class Post < ActiveRecord::Base
  belongs_to :author
end

$selects = 0
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  $selects += 1 if payload[:name] != "SCHEMA" && payload[:sql].to_s.lstrip.upcase.start_with?("SELECT")
end

def measure
  $selects = 0
  value = yield
  [value, $selects]
end

def titles(rel) = rel.map(&:title).sort

STEPS = {}

STEPS["C01"] = lambda do
  a = Author.find(1)
  out = []
  step = lambda do |op, &blk|
    value, n = measure(&blk)
    out << { op: op, loaded: a.posts.loaded?, selects: n, size: value }
  end
  step.call("start") { nil }
  step.call("load") { a.posts.load.size }
  step.call("size") { a.posts.size }
  step.call("to_a") { a.posts.to_a.size }
  step.call("reset") { a.posts.reset; nil }
  step.call("reload") { a.posts.reload.size }
  step.call("count") { a.posts.count }
  step.call("where") { a.posts.where(title: "p2").to_a.size }
  out
end

STEPS["C02"] = lambda do
  a = Author.find(1)
  a.posts.load
  created, n_create = measure { a.posts.create!(title: "n1") }
  size_after, n_size = measure { a.posts.size }
  titles_after, n_titles = measure { titles(a.posts) }
  _, n_delete = measure { a.posts.destroy(created) }
  titles_deleted, n_after_delete = measure { titles(a.posts) }
  fresh, n_fresh = measure { titles(a.posts.reload) }
  { create_selects: n_create, size: size_after, size_selects: n_size, titles: titles_after, titles_selects: n_titles,
    delete_selects: n_delete, after_delete: titles_deleted, after_delete_selects: n_after_delete,
    fresh: fresh, fresh_selects: n_fresh }
end

STEPS["C03"] = lambda do
  post = Post.find(1)
  first, n1 = measure { post.author.name }
  again, n2 = measure { post.author.name }
  post.author_id = 2
  moved, n3 = measure { post.author.name }
  bob = Author.find(2)
  ann = Author.find(1)
  post.author = ann
  replaced, n4 = measure { [post.author.name, post.author_id] }
  { first: [first, n1], again: [again, n2], after_fk_change: [moved, n3], replaced: [replaced, n4] }
end

STEPS["C04"] = lambda do
  a, n_load = measure { Author.preload(:posts).find(1) }
  to_a, n_to_a = measure { a.posts.to_a.size }
  size, n_size = measure { a.posts.size }
  any, n_any = measure { a.posts.any? }
  first, n_first = measure { a.posts.first.title }
  where, n_where = measure { a.posts.where(title: "p2").to_a.size }
  count, n_count = measure { a.posts.count }
  exists, n_exists = measure { a.posts.exists? }
  { load_selects: n_load, to_a: [to_a, n_to_a], size: [size, n_size], any: [any, n_any], first: [first, n_first],
    where: [where, n_where], count: [count, n_count], exists: [exists, n_exists] }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
