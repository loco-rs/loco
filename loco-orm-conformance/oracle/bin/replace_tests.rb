# frozen_string_literal: true

# Replaces the tests of an existing trace by the same-id tests of another trace (the isolated re-run).
# Usage: ruby bin/replace_tests.rb TRACE.json ISOLATED.json
require "json"
trace_path, iso_path = ARGV
abort "usage: replace_tests.rb TRACE ISOLATED" unless iso_path
trace = JSON.parse(File.read(trace_path))
iso = JSON.parse(File.read(iso_path))["tests"].to_h { |t| [t["id"], t] }
abort "isolated run recorded no tests" if iso.empty?
replaced = 0
trace["tests"] = trace["tests"].map do |t|
  next t unless iso.key?(t["id"])
  replaced += 1
  iso.fetch(t["id"])
end
abort "no test of the trace matched the isolated run" if replaced.zero?
File.write(trace_path, JSON.pretty_generate(trace) + "\n")
puts "#{trace_path}: replaced #{replaced} test(s)"
