#!/usr/bin/env bash
# Records a small sample of the committed traces again and compares: the committed answers must be what the
# recorder and Rails give today. Fails (exit 1) on any difference that the committed trace does not mark volatile.
#
#   RAILS_DIR=<rails checkout> ./check_sample.sh [files per adapter, default 4] [sample number]
#
# The sample is taken from every file that has a trace, in an order that mixes the areas. Its number is the day
# (days since 1970) unless given, so each day takes the next files and all of them get their turn; give the number
# to repeat a sample. Nothing under traces/ is changed: the new recordings are left in scratch/sample/traces.
#   ORACLE_ADAPTERS="sqlite3 postgresql"   the adapters to check
#   ORACLE_FILES="<test/cases/...rb> ..."  these files instead of a sample
#   ORM_PG18_URL=<url>                     see bin/record_file.sh; without it four tests are not checked
set -uo pipefail
cd "$(dirname "$0")"
COUNT="${1:-4}"; NUMBER="${2:-$(($(date +%s) / 86400))}"
SCRATCH="$PWD/scratch/sample"
rm -rf "$SCRATCH/traces"
mkdir -p "$SCRATCH/traces"
export ORACLE_TRACES="$SCRATCH/traces" ORACLE_WORK="$SCRATCH/work"
status=0
for adapter in ${ORACLE_ADAPTERS:-sqlite3 postgresql}; do
  case "$adapter" in sqlite3) dir=sqlite;; postgresql) dir=postgres;; *) echo "bad adapter $adapter"; exit 2;; esac
  if [ -n "${ORACLE_FILES:-}" ]; then
    files="$(tr ' ' '\n' <<< "$ORACLE_FILES")"
  else
    files="$(ruby -rdigest -e '
      dir, count, number = ARGV[0], ARGV[1].to_i, ARGV[2].to_i
      all = File.readlines("inscope.tsv", chomp: true).map { |l| l.split("\t").last }
        .select { |f| File.exist?("traces/#{dir}/#{f.delete_prefix("test/cases/").delete_prefix("test/").sub(/\.rb\z/, ".json")}") }
        .sort_by { |f| Digest::SHA256.hexdigest(f) }
      puts all.rotate(count * number).first(count)' "$dir" "$COUNT" "$NUMBER")"
  fi
  rels=()
  for file in $files; do
    # A trace that could not be recorded is missing from the new ones, which the comparison reports.
    bin/record_file.sh "$adapter" "$file" 0
    rel="${file#test/cases/}"; rel="${rel#test/}"; rel="${rel%.rb}.json"
    rels+=("$dir/$rel")
    [ "$dir" = sqlite ] && [ -f "traces/sqlite-rev/$rel" ] && rels+=("sqlite-rev/$rel")
  done
  echo "== $adapter, sample $NUMBER: ${rels[*]}"
  ruby bin/diff_traces.rb --list --strict traces "$ORACLE_TRACES" "${rels[@]}" || status=1
done
if [ "$status" = 0 ]; then echo "check_sample: ok"; else echo "check_sample: the committed traces differ from a new recording"; fi
exit "$status"
