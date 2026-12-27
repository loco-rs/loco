# frozen_string_literal: true

# Runs bin/record_file.sh over every file in inscope.tsv with N workers. Each
# worker has its own databases and work dir, so files never share state.
# Usage: ruby bin/record_all.rb <adapter> [jobs] [filter-regexp]
here = File.expand_path("..", __dir__)
adapter = ARGV.fetch(0)
jobs = (ARGV[1] || 4).to_i
filter = ARGV[2] && Regexp.new(ARGV[2])
files = File.readlines(File.join(here, "inscope.tsv"), chomp: true).map { |l| l.split("\t").last }
files = files.grep(filter) if filter
q = Queue.new
files.each { |f| q << f }
log = File.open(File.join(here, "scratch", "record_all-#{adapter}.log"), "a")
mutex = Mutex.new
threads = Array.new(jobs) do |w|
  Thread.new do
    while (f = (q.pop(true) rescue nil))
      out = IO.popen([File.join(here, "bin", "record_file.sh"), adapter, f, w.to_s], err: [:child, :out], &:read)
      mutex.synchronize { log.puts(out); log.flush; puts out }
    end
  end
end
threads.each(&:join)
