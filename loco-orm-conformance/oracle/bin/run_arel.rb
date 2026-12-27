# frozen_string_literal: true

# Loads every Rails Arel test file into one process, as upstream's
# `rake test:arel` does (activerecord/Rakefile:61), under the Arel recorder.
# Usage (see record_arel.sh): ruby -I<ar>/test bin/run_arel.rb
require_relative "../lib/arel_recorder"

files = Dir[File.join(Oracle::AR_ROOT, "test/cases/arel/**/*_test.rb")].sort
files.each { |f| require f }
ARGV.replace(["--seed", "1"]) if ARGV.empty?
