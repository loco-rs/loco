# frozen_string_literal: true

# Replaces the tests of an existing trace by the same-id tests of another trace (the isolated re-run).
# Usage: ruby bin/replace_tests.rb TRACE.json ISOLATED.json [--add]
# --add (D3770): a test of ISOLATED that TRACE does not hold yet is added too (a test Rails defines only on
# another server, e.g. `if database_version >= 18_00_00`); a trace whose tests are in id order stays in id order.
require "json"
trace_path, iso_path, flag = ARGV
abort "usage: replace_tests.rb TRACE ISOLATED [--add]" unless iso_path && [nil, "--add"].include?(flag)
add = flag == "--add"
trace = JSON.parse(File.read(trace_path))
iso = JSON.parse(File.read(iso_path))["tests"].to_h { |t| [t["id"], t] }
abort "isolated run recorded no tests" if iso.empty?
replaced = 0
ids = trace["tests"].map { |t| t["id"] }
trace["tests"] = trace["tests"].map do |t|
  next t unless iso.key?(t["id"])
  replaced += 1
  iso.fetch(t["id"])
end
added = 0
if add
  sorted = ids == ids.sort
  iso.each_value do |t|
    next if ids.include?(t["id"])
    trace["tests"] << t
    added += 1
  end
  trace["tests"].sort_by! { |t| t["id"] } if sorted
end
abort "no test of the trace matched the isolated run" if (replaced + added).zero?
File.write(trace_path, JSON.pretty_generate(trace) + "\n")
puts "#{trace_path}: replaced #{replaced} test(s)#{add ? ", added #{added}" : ""}"
