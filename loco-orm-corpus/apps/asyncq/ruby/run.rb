# Asyncq, ActiveRecord side (D1886). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
ActiveRecord.async_query_executor = :global_thread_pool
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end


# Outside a request there is no executor wrapping the work: open the session the async queries need.
ActiveRecord::Base.asynchronous_queries_tracker.start_session

class Post < ActiveRecord::Base; end
class Ghost < ActiveRecord::Base; end

def counting
  n = 0
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") { |*, p| n += 1 unless p[:name] == "SCHEMA" || p[:name] == "TRANSACTION" }
  value = yield
  [value, n]
ensure
  ActiveSupport::Notifications.unsubscribe(sub) if sub
end

STEPS = {}

# A01 load_async: scheduled until read, the rows are the sync rows.
STEPS["A01"] = lambda do
  sync = Post.where(published: true).order(:id).to_a.map(&:id)
  r = Post.where(published: true).order(:id).load_async
  before = [r.loaded?, r.scheduled?]
  rows = r.to_a.map(&:id)
  { equal: rows == sync, rows: rows, before: before, after: [r.loaded?, r.scheduled?] }
end

# A02 async_count equals count.
STEPS["A02"] = lambda do
  { count: Post.async_count.value, sync: Post.count, where: Post.where(published: false).async_count.value, where_sync: Post.where(published: false).count }
end

# A03 async_sum, async_minimum, async_maximum equal the sync forms.
STEPS["A03"] = lambda do
  { sum: Post.async_sum(:views).value, min: Post.async_minimum(:views).value, max: Post.async_maximum(:views).value,
    equal: [Post.async_sum(:views).value == Post.sum(:views), Post.async_minimum(:views).value == Post.minimum(:views),
            Post.async_maximum(:views).value == Post.maximum(:views)] }
end

# A04 async_average.
STEPS["A04"] = lambda do
  { avg: Post.async_average(:views).value.then { |v| format("%.2f", v) }, none: Post.where(id: 0).async_average(:views).value }
end

# A05 async_pluck.
STEPS["A05"] = lambda do
  { one: Post.order(:id).limit(3).async_pluck(:title).value, two: Post.order(:id).limit(2).async_pluck(:title, :views).value,
    equal: Post.order(:id).async_pluck(:title).value == Post.order(:id).pluck(:title) }
end

# A06 async_pick.
STEPS["A06"] = lambda do
  { one: Post.order(:id).async_pick(:title).value, two: Post.order(views: :desc).async_pick(:title, :views).value, none: Post.where(id: 0).async_pick(:title).value }
end

# A07 async_ids.
STEPS["A07"] = lambda do
  { ids: Post.where(published: false).order(:id).async_ids.value, equal: Post.where(published: false).order(:id).async_ids.value == Post.where(published: false).order(:id).ids }
end

# A08 two queries in flight, read together.
STEPS["A08"] = lambda do
  a = Post.async_count
  b = Post.async_sum(:views)
  c = Post.where(published: true).load_async
  { count: a.value, sum: b.value, rows: c.to_a.size }
end

# A09 an error surfaces when the result is read, not when it starts.
STEPS["A09"] = lambda do
  started = begin
    r = Ghost.async_count
    true
  rescue StandardError
    false
  end
  read = begin
    r.value
    nil
  rescue ActiveRecord::StatementInvalid
    "statement_invalid"
  end
  { started: started, read: read }
end

# A10 inside a transaction the query is not scheduled in the background.
STEPS["A10"] = lambda do
  Post.transaction do
    r = Post.where(published: true).order(:id).load_async
    raised = {}
    { count: -> { Post.async_count }, sum: -> { Post.async_sum(:views) }, minimum: -> { Post.async_minimum(:views) },
      maximum: -> { Post.async_maximum(:views) }, average: -> { Post.async_average(:views) }, ids: -> { Post.async_ids },
      pluck: -> { Post.async_pluck(:title) }, pick: -> { Post.async_pick(:title) } }.each do |k, f|
      begin
        f.call
        raised[k] = nil
      rescue ActiveRecord::AsynchronousQueryInsideTransactionError => e
        raised[k] = e.message
      end
    end
    { scheduled: r.scheduled?, loaded: r.loaded?, rows: r.to_a.map(&:id).size, raised: raised }
  end
end

# A11 a relation loaded async and read many times is one statement.
STEPS["A11"] = lambda do
  (_, n) = counting do
    r = Post.where(published: true).order(:id).load_async
    r.to_a
    r.to_a
    r.each { |p| p }
    r.size
    r.empty?
  end
  { statements: n }
end

# A12 reset loads again.
STEPS["A12"] = lambda do
  (_, n) = counting do
    r = Post.where(published: true).load_async
    r.to_a
    r.reset
    r.to_a.size
  end
  { statements: n }
end

# A13 limits and orders keep their meaning.
STEPS["A13"] = lambda do
  { desc: Post.order(views: :desc).limit(3).load_async.to_a.map(&:id), offset: Post.order(:id).offset(10).load_async.to_a.map(&:id),
    grouped: Post.group(:author_id).order(:author_id).async_count.value.to_a }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
