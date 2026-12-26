require "json"
require_relative "models"

RUNS = 5

def time(n)
  runs = Array.new(RUNS) do
    t = Process.clock_gettime(Process::CLOCK_MONOTONIC)
    n.times { |i| yield i }
    (Process.clock_gettime(Process::CLOCK_MONOTONIC) - t) * 1e6 / n
  end
  runs.sort[RUNS / 2]
end

path = ENV["BENCH_SQLITE"] || "data/bench.db"
require "fileutils"
FileUtils.mkdir_p(File.dirname(path))
connect(path)
ActiveRecord::Migration.verbose = false
CreateSchema.migrate(:up)
ExtraSchema.migrate(:up) if ENV["BENCH_MODE"] == "extra"
100.times do |u|
  user = User.create!(email: "u#{u}@x.test", name: "User #{u}")
  10.times { |p| user.posts.create!(title: "P#{u}-#{p}", body: "body", votes: p, published_at: Time.utc(2026, 1, 1)) }
end

if ENV["BENCH_MODE"] == "extra"
  EXTRA_SEED.each { |sql| ActiveRecord::Base.connection.execute(sql) }
end

yjit = defined?(RubyVM::YJIT) && RubyVM::YJIT.enabled?
backend = ENV["BENCH_BACKEND"] || "sqlite"

if ENV["BENCH_MODE"] == "concurrent"
  secs = (ENV["BENCH_CONC_SECS"] || "5").to_i
  counts = (ENV["BENCH_CONC"] || "1,8,32").split(",").map(&:to_i)
  drive = lambda do |n, dur|
    stop = false
    totals = Array.new(n, 0)
    t = Process.clock_gettime(Process::CLOCK_MONOTONIC)
    threads = Array.new(n) do |k|
      Thread.new do
        i = k * 37
        c = 0
        until stop
          ActiveRecord::Base.with_connection { Post.find((i % 1000) + 1) }
          i += 1
          c += 1
        end
        totals[k] = c
      end
    end
    sleep dur
    stop = true
    threads.each(&:join)
    [totals.sum, Process.clock_gettime(Process::CLOCK_MONOTONIC) - t]
  end
  out = {}
  counts.each do |n|
    drive.call(n, 1)
    ops, wall = drive.call(n, secs)
    warn "  threads=#{n}: #{ops} ops in #{wall.round(2)}s = #{(ops / wall).round} ops/s"
    out[n.to_s] = ops / wall
  end
  puts JSON.pretty_generate(
    orm: "activerecord #{ActiveRecord.version} / ruby #{RUBY_VERSION}", backend: backend, yjit: yjit,
    scenario: "b1 find by pk, N concurrent threads (GVL), pool 32, fixed duration", unit: "ops/s",
    concurrent_b1_ops_per_s: out
  )
  exit
end

if ENV["BENCH_MODE"] == "extra"
  # time a batch whose setup (untimed) runs before every iteration
  time_with_setup = lambda do |n, setup, body|
    runs = Array.new(RUNS) do
      total = 0.0
      n.times do
        setup.call
        t = Process.clock_gettime(Process::CLOCK_MONOTONIC)
        body.call
        total += Process.clock_gettime(Process::CLOCK_MONOTONIC) - t
      end
      total * 1e6 / n
    end
    runs.sort[RUNS / 2]
  end
  sink = User.create!(email: "sink@x.test", name: "Sink")
  now = Time.now.utc
  rows = lambda do |n, prefix|
    Array.new(n) { |i| { user_id: sink.id, title: "#{prefix}#{i}", votes: 0, created_at: now, updated_at: now } }
  end
  c1 = time(200) do
    us = User.includes(posts: :comments).order(:id).limit(20).to_a
    raise unless us.size == 20 && us.sum { |u| u.posts.sum { |p| p.comments.size } } == 600
  end
  c2 = time(200) do
    ps = Post.includes(:tags).order(:id).limit(100).to_a
    raise unless ps.size == 100 && ps.sum { |p| p.tags.size } == 200
  end
  c3 = time(200) do
    is = Image.includes(:imageable).order(:id).limit(100).to_a
    raise unless is.size == 100
  end
  c4 = time(500) do
    us = User.joins(:posts).merge(Post.popular).distinct.order(:id).limit(50).to_a
    raise unless us.size == 50
  end
  batch = nil
  c5 = time_with_setup.call(10, -> { Post.where(user_id: sink.id).delete_all; batch = rows.call(1000, "bulk") }, -> { Post.insert_all(batch) })
  Post.where(user_id: sink.id).delete_all
  c6 = time(2_000) { raise unless Post.where(user_id: 5).update_all(votes: 7) == 10 }
  c7 = time_with_setup.call(100, -> { Post.insert_all(rows.call(100, "del")) }, -> { raise unless Post.where(user_id: sink.id).delete_all == 100 })
  c8 = time(2_000) { Post.where("votes >= 5").count }
  c9 = time(5_000) { raise unless Post.where(user_id: 5).exists? }
  c10 = time(1_000) { raise unless Post.order(:id).limit(100).pluck(:title).size == 100 }
  c11 = time(5_000) { |i| raise unless User.find_by(email: "u#{i % 100}@x.test") }
  puts JSON.pretty_generate(
    orm: "activerecord #{ActiveRecord.version} / ruby #{RUBY_VERSION}", backend: backend, yjit: yjit,
    unit: "us/op (median of 5 runs); c5 and c7 are per batch (1000 rows / 100 rows)",
    c1_nested_includes_3level: c1, c2_has_many_through_includes: c2, c3_polymorphic_includes: c3, c4_scope_join: c4,
    c5_insert_all_1k: c5, c6_update_all: c6, c7_delete_all_100: c7, c8_count: c8, c9_exists: c9,
    c10_pluck_100: c10, c11_find_by_indexed: c11
  )
  exit
end

b1 = time(10_000) { |i| Post.find((i % 1000) + 1) }
b2 = time(1_000) { raise unless Post.order(:id).limit(100).to_a.size == 100 }
b3 = time(5_000) { |i| Post.create!(user_id: 1, title: "new#{i}") }
Post.where("id > 1000").delete_all # restore 100x10 for b4/b5 (not timed)
loaded = Post.find(1)
b4 = time(5_000) { loaded.votes += 1; loaded.save! }
b5 = time(200) do
  us = User.includes(:posts).order(:id).limit(100).to_a
  raise unless us.size == 100 && us[0].posts.size == 10
end

puts JSON.pretty_generate(
  orm: "activerecord #{ActiveRecord.version} / ruby #{RUBY_VERSION}", backend: backend, yjit: yjit,
  unit: "us/op (median of 5 runs)",
  b1_find_by_pk: b1, b2_list_100: b2, b3_insert: b3, b4_update_one_column: b4, b5_eager_100_users_posts: b5,
  notes: "default AR settings (query cache off outside a request/executor; prepared statements on). b3/b4 each run in AR's implicit per-save transaction (BEGIN/COMMIT). b4: post loaded once, each op = votes += 1; save! (UPDATE votes, updated_at). b5 = includes(:posts) => 2 statements"
)
