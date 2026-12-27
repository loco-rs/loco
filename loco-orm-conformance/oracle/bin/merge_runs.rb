# frozen_string_literal: true

# Stability pass (PLAN §5.1): every file is recorded twice, the second time with
# another seed and under another date and time (bin/clock.sh). This merges run A
# and run B into one trace: run A's values are kept, and any recorded item
# (Arel compile or AR assertion) whose value differs between the runs gets
# "volatile": true. A test whose outcome differs gets "flaky": true; a test
# seen in only one run gets "unstable": true.
#
# Usage: ruby bin/merge_runs.rb A.json B.json OUT.json

require "json"
require "zlib"

a_path, b_path, out_path = ARGV
abort "usage: merge_runs.rb A B OUT" unless out_path

# Directories of the recording machine are written as fixed names, so a trace
# does not depend on where it was recorded. The work directory comes first: it
# is normally inside the oracle's own.
PLACES = {
  ENV["ORACLE_WORKDIR"] => "/work",
  ENV["ORACLE_AR_ROOT"]&.delete_suffix("/activerecord")&.delete_suffix("/activemodel") => "/rails",
  File.expand_path("..", __dir__) => "/oracle"
}.reject { |dir, _| dir.to_s.empty? }.freeze

# The database is named after the parallel worker that recorded the file, and Rails derives the migrator's advisory
# lock from that name. Every file is written as worker 0 would have recorded it.
WORKER_DB = ENV["ORACLE_DB_PREFIX"]
FIRST_DB = WORKER_DB&.sub(/_w\d+\z/, "_w0")

# `ActiveRecord::Migrator::MIGRATOR_SALT` times the checksum of the database name.
def lock_id(database)
  (2_053_462_845 * Zlib.crc32(database)).to_s
end

# What differs between workers => what worker 0 records.
WORKER_TEXT = WORKER_DB.to_s.empty? ? {} : {
  lock_id("#{WORKER_DB}_1") => lock_id("#{FIRST_DB}_1"),
  lock_id("#{WORKER_DB}_2") => lock_id("#{FIRST_DB}_2"),
  WORKER_DB => FIRST_DB
}.freeze

def read_run(path)
  text = File.read(path, encoding: "UTF-8")
  WORKER_TEXT.each { |own, first| text = text.gsub(own, first) }
  PLACES.each { |dir, name| text = text.gsub(dir, name) }
  JSON.parse(text)
end

a = read_run(a_path)
b = File.exist?(b_path) ? read_run(b_path) : { "tests" => [] }
b_tests = b["tests"].to_h { |t| [t["id"], t] }

# The part of an item that must be equal across runs.
def comparable(item)
  item.reject { |k, _| %w[volatile volatile_paths statements_volatile].include?(k) }
end

# JSON paths (as "value.attributes.updated_at") where two values differ, so a
# consumer can still check the stable parts of a volatile value. Every path is
# listed: a consumer compares whatever is not.
def diff_paths(x, y, path = "", out = [])
  if x.is_a?(Hash) && y.is_a?(Hash) && x.keys.sort == y.keys.sort
    x.each_key { |k| diff_paths(x[k], y[k], path.empty? ? k.to_s : "#{path}.#{k}", out) }
  elsif x.is_a?(Array) && y.is_a?(Array) && x.size == y.size
    x.each_index { |i| diff_paths(x[i], y[i], "#{path}[#{i}]", out) }
  elsif x != y
    out << path
  end
  out
end

def item_key(item)
  [item["line"], item["occurrence"], item["kind"]]
end

a["tests"].each do |t|
  bt = b_tests.delete(t["id"])
  unless bt
    t["unstable"] = true
    next
  end
  t["flaky"] = true if bt["outcome"] != t["outcome"]
  # A schema that an earlier test has loaded is not loaded again, and threads can race for it: how many schema queries
  # a test runs depends on the order of the tests.
  t["schema_queries_volatile"] = true if bt["schema_queries"] != t["schema_queries"]
  %w[compiles assertions].each do |field|
    next unless t[field]
    others = (bt[field] || []).to_h { |i| [item_key(i), i] }
    t[field].each do |item|
      o = others[item_key(item)]
      if o.nil?
        item["volatile"] = true
        next
      end
      # Statements are compared separately: a differing statement log does not
      # make the asserted value volatile, but is flagged on its own.
      sa = item["statements"]
      sb = o["statements"]
      ia = comparable(item).reject { |k, _| k == "statements" }
      ib = comparable(o).reject { |k, _| k == "statements" }
      if ia != ib
        item["volatile"] = true
        item["volatile_paths"] = diff_paths(ia, ib)
      end
      item["statements_volatile"] = true if sa != sb
    end
  end
end
b_tests.each_value { |t| a["tests"] << t.merge("unstable" => true) }
a["tests"].sort_by! { |t| t["id"] }
a["runs"] = 2

File.write(out_path, JSON.pretty_generate(a) + "\n")
