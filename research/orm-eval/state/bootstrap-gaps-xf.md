# bootstrap.sh gaps found by XF (scripts/orm is protected: a proposed diff, not applied)

Found while rerunning the corpus on a fresh merge: `corpus_diff.py` runs the Ruby side under `bundler/setup` with
`research/orm-eval/activerecord/Gemfile`, but `bootstrap.sh` installs gems one by one (`gem install activerecord -v 8.1.4.1`, `sqlite3`,
`pg`). A gem added to the Gemfile later (the base added `activejob`, which pulls `globalid`) is missing, and every corpus app's Ruby
side dies with `Bundler::GemNotFound: Could not find activejob-8.1.4.1, globalid-1.5.0`, reported as `ar: None` on every step.
`psycopg` is already handled (line 34).

```diff
--- a/scripts/orm/bootstrap.sh
+++ b/scripts/orm/bootstrap.sh
@@ gem list -i sqlite3 ... gem install sqlite3 --no-document ...
+# The corpus' Ruby side runs under bundler/setup with the AR Gemfile: install what it lists, so a gem the Gemfile gains
+# (activejob, D1859d) is there on the next bootstrap.
+BUNDLE_GEMFILE="$ROOT/research/orm-eval/activerecord/Gemfile" bundle check >/dev/null 2>&1 \
+  || BUNDLE_GEMFILE="$ROOT/research/orm-eval/activerecord/Gemfile" bundle install --quiet >/dev/null 2>&1
```

And in the verify checklist loop (around line 40), add `"BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile bundle check"`.
Until it lands: after pulling the base, run `BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile bundle install`.
