# frozen_string_literal: true

# Runs one Rails activerecord test file under the assertion recorder.
# Usage (see bin/record_file.sh): ruby -I<ar>/test bin/run_ar.rb <seed>
# with ORACLE_FILE naming the test file relative to activerecord/.
require "cases/helper"            # connects (ARCONN) and loads test/schema/schema.rb
require_relative "../lib/ar_recorder"

# ORACLE_REVERSE_UNORDERED=1: record with `PRAGMA reverse_unordered_selects = ON`, the pragma of the
# verify's reverse run, for rows whose Rails result depends on scan order (traces/sqlite-rev, D3025).
if ENV["ORACLE_REVERSE_UNORDERED"] == "1" && ENV["ARCONN"] == "sqlite3"
  ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(Module.new do
    def configure_connection
      super
      raw_execute("PRAGMA reverse_unordered_selects = ON", "SCHEMA")
    end
  end)
  # The helper already opened its connections: set the pragma on them too.
  ActiveRecord::Base.connection_handler.connection_pool_list(:all).each do |pool|
    pool.connections.each { |c| c.execute("PRAGMA reverse_unordered_selects = ON", "SCHEMA") }
  end
end

seed = ARGV.shift || "1"
require File.join(Oracle::AR_ROOT, Oracle::FILE)
# ORACLE_NO_ISOLATION=1: a test that includes ActiveSupport::Testing::Isolation runs in a forked (or spawned) process,
# whose recording is lost with the child. Run it in this process instead (its own setup/teardown restore what it changes).
if ENV["ORACLE_NO_ISOLATION"] == "1" && defined?(ActiveSupport::Testing::Isolation)
  in_process = Module.new do
    def run_in_isolation
      yield
      [Struct.new(:success?).new(true), [Marshal.dump(Minitest::Result.from(self))].pack("m").unpack1("m")]
    end
  end
  ActiveSupport::Testing::Isolation::Forking.prepend(in_process)
  ActiveSupport::Testing::Isolation::Subprocess.prepend(in_process)
end
# ORACLE_ISOLATION_CARRY=1: keep the fork (a test that removes and reloads constants must not do so here) and carry
# what the child recorded back to this process through a temporary file.
if ENV["ORACLE_ISOLATION_CARRY"] == "1" && defined?(ActiveSupport::Testing::Isolation)
  require "tempfile"
  carry = Module.new do
    def run_in_isolation(&blk)
      Tempfile.create("oracle-carry") do |file|
        path = file.path
        status, result = super() do
          blk.call
          File.binwrite(path, Marshal.dump(Oracle.instance_variable_get(:@tests).values))
        end
        mine = Oracle.instance_variable_get(:@tests)
        (Marshal.load(File.binread(path)) rescue []).each do |entry|
          Oracle.store(entry) unless mine.key?(entry["id"])
        end
        [status, result]
      end
    end
  end
  ActiveSupport::Testing::Isolation::Forking.prepend(carry)
end
# ORACLE_ONLY: a minitest `-n` pattern; bin/record_isolated.sh records just those tests on a clean database.
ARGV.replace(["--seed", seed] + (ENV["ORACLE_ONLY"] ? ["-n", ENV["ORACLE_ONLY"]] : []))
