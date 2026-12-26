# frozen_string_literal: true

# Lists the in-scope activerecord test files with their area (PLAN §5, D6).
# The path rules are the seven in-scope areas of
# research/orm-eval/activerecord/testcount/classify.py (REPORT.md §10).
# Arel files are recorded separately (record_arel.sh) and are excluded here.
# Usage: ruby bin/inscope.rb <activerecord dir>  -> "area<TAB>test/cases/<file>"

RULES = [
  ["associations", /\A(associations\/|associations_test|autosave_association|nested_attributes_test|habtm_|counter_cache|association_route|reflection_test|strict_loading|delegated_type|inverse)/],
  ["callbacks", /\A(callbacks_test|transaction_callbacks|nested_attributes_with_callbacks|suppressor)/],
  ["transactions", /\A(transactions_test|transaction_isolation|transaction_instrumentation)/],
  ["migrations", /\A(migration\/|migration_test|migrator_test|invertible_migration|multi_db_migrator|schema_dumper|schema_loading|active_record_schema|comment_test|column_definition|tasks\/|view_test)/],
  ["validations", /\A(validations\/|validations_test)/],
  ["querying", /\A(relation\/|relation_test|relations_test|finder_|calculations|batches|scoping\/|null_relation|excluding|annotate|sanitize|bind_parameter|query_cache|explain|asynchronous_queries|statement_cache|shuffle_unordered|unsafe_raw_sql|table_metadata|query_logs|query_intent|column_alias|result_test|fast_path)/],
  ["persistence", /\A(persistence\/|persistence_test|dirty_test|timestamp_test|touch_later|insert_all|create_or_find_by|locking_test|custom_locking|dup_test|clone_test|readonly_test|defaults_test|primary_keys|signed_id|secure_token|token_for|normalized_attribute)/],
].freeze

cases = File.join(ARGV.fetch(0), "test", "cases")
Dir.chdir(cases) do
  Dir["**/*_test.rb"].sort.each do |f|
    next if f.start_with?("arel/")
    src = File.read(f, encoding: "UTF-8")
    next unless src.match?(/^\s*(def test_|test ['"])/)
    area = RULES.find { |_, r| r.match?(f) }&.first
    puts "#{area}\ttest/cases/#{f}" if area
  end
end
