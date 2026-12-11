# frozen_string_literal: true

# Runs one Rails activerecord test file under the assertion recorder.
# Usage (see bin/record_file.sh): ruby -I<ar>/test bin/run_ar.rb <seed>
# with ORACLE_FILE naming the test file relative to activerecord/.
require "cases/helper"            # connects (ARCONN) and loads test/schema/schema.rb
require_relative "../lib/ar_recorder"

seed = ARGV.shift || "1"
require File.join(Oracle::AR_ROOT, Oracle::FILE)
# ORACLE_ONLY: a minitest `-n` pattern; bin/record_isolated.sh records just those tests on a clean database.
ARGV.replace(["--seed", seed] + (ENV["ORACLE_ONLY"] ? ["-n", ENV["ORACLE_ONLY"]] : []))
