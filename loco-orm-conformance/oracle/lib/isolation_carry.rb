# frozen_string_literal: true

# A test that includes ActiveSupport::Testing::Isolation runs in a forked process. This keeps the fork and
# carries what the child recorded back to the parent through a temporary file. Used by bin/run_ar.rb
# (ORACLE_ISOLATION_CARRY=1) and bin/run_am.rb.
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
