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

Dir.mkdir("data") unless Dir.exist?("data")
connect("data/bench.db")
ActiveRecord::Migration.verbose = false
CreateSchema.migrate(:up)
100.times do |u|
  user = User.create!(email: "u#{u}@x.test", name: "User #{u}")
  10.times { |p| user.posts.create!(title: "P#{u}-#{p}", body: "body", votes: p, published_at: Time.utc(2026, 1, 1)) }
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
  orm: "activerecord #{ActiveRecord.version} / sqlite3 gem #{SQLite3::VERSION} / ruby #{RUBY_VERSION}",
  unit: "us/op (median of 5 runs)",
  b1_find_by_pk: b1, b2_list_100: b2, b3_insert: b3, b4_update_one_column: b4, b5_eager_100_users_posts: b5,
  notes: "default AR settings (query cache off outside a request/executor; prepared statements on). b3/b4 each run in AR's implicit per-save transaction (BEGIN/COMMIT). b4: post loaded once, each op = votes += 1; save! (UPDATE votes, updated_at). b5 = includes(:posts) => 2 statements"
)
