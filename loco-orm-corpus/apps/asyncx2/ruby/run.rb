# asyncx2, ActiveRecord side (D2110). `ruby run.rb <db> [B01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
ActiveRecord.async_query_executor = :global_thread_pool
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

ActiveRecord::Base.asynchronous_queries_tracker.start_session

class Author < ActiveRecord::Base
  has_many :posts
end

class Post < ActiveRecord::Base
  belongs_to :author
end

class Ghost < ActiveRecord::Base; end

def counting
  n = 0
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") { |*, p| n += 1 unless p[:name] == "SCHEMA" || p[:name] == "TRANSACTION" }
  value = yield
  [value, n]
ensure
  ActiveSupport::Notifications.unsubscribe(sub) if sub
end

def na(why) = { "n_a" => why }

STEPS = {}

# B01 load_async with includes: the preload runs with the load, reading the association costs nothing.
STEPS["B01"] = lambda do
  (rows, statements) = counting do
    r = Post.includes(:author).order(:id).load_async
    r.to_a
  end
  (names, after) = counting { rows.map { |p| p.author.name } }
  { rows: rows.size, statements: statements, names: names, after_statements: after,
    nested: Author.includes(:posts).order(:id).load_async.to_a.map { |a| [a.name, a.posts.map(&:title).sort] } }
end

# B02 several background queries read in the opposite order.
STEPS["B02"] = lambda do
  count = Post.async_count
  sum = Post.async_sum(:views)
  pluck = Post.where(published: true).order(:id).async_pluck(:title)
  rows = Post.where(author_id: 1).order(:id).load_async
  { rows: rows.to_a.map(&:title), pluck: pluck.value, sum: sum.value, count: count.value }
end

# B03 promises chained with then.
STEPS["B03"] = lambda do
  count = Post.async_count
  doubled = count.then { |n| n * 2 }.then { |n| n + 1 }
  # Whether it is pending before the read depends on the clock.
  value = count.value
  { doubled: doubled.value, count: value, pending_after: count.pending?,
    pluck: Post.where(author_id: 2).order(:id).async_pluck(:title).then { |t| t.map(&:upcase) }.value }
end

# B04 a failed promise: the error surfaces at value, the block never runs.
STEPS["B04"] = lambda do
  ran = false
  promise = Ghost.async_count.then { |n| ran = true; n }
  error = begin
    promise.value
    nil
  rescue ActiveRecord::StatementInvalid
    "statement_invalid"
  end
  { error: error, then_ran: ran, after: Post.async_count.value }
end

# B05 empty results and multi-column forms.
STEPS["B05"] = lambda do
  none = Post.where(id: 0)
  { count: none.async_count.value, sum: none.async_sum(:views).value, min: none.async_minimum(:views).value, avg: none.async_average(:views).value,
    pluck_pairs: Post.order(:id).limit(3).async_pluck(:id, :title).value, pick: Post.order(views: :desc).async_pick(:title, :views).value,
    pick_none: none.async_pick(:title).value }
end

# B06 a joined relation and a distinct count.
STEPS["B06"] = lambda do
  { joined: Post.joins(:author).where(authors: { name: "bob" }).async_count.value, distinct: Post.distinct.async_count(:author_id).value,
    exists: Post.where(published: false).async_ids.value.size }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
