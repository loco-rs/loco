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
100.times do |u|
  user = User.create!(email: "u#{u}@x.test", name: "User #{u}")
  10.times { |p| user.posts.create!(title: "P#{u}-#{p}", body: "body", votes: p, published_at: Time.utc(2026, 1, 1)) }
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
