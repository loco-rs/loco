# frozen_string_literal: true

# Runs one Rails activemodel test file under the assertion recorder, in a process of its own as
# upstream's `rake test:isolated` does.
# Usage (see record_am.sh): ruby -I<am>/lib -I<am>/test bin/run_am.rb <seed>
# with ORACLE_FILE naming the test file relative to activemodel/.
ENV["RAILS_MINITEST_PLUGIN"] ||= "true" # as activemodel/Rakefile
require "cases/helper"
require_relative "../lib/am_recorder"

seed = ARGV.shift || "1"
require File.join(Oracle::AR_ROOT, Oracle::FILE)
require_relative "../lib/isolation_carry" if defined?(ActiveSupport::Testing::Isolation)
ARGV.replace(["--seed", seed])
