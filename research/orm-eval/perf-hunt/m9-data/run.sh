#!/bin/bash
W=/home/user/orm-bench-work/cerf-kpi
unset CARGO_INCREMENTAL RUSTC_WRAPPER CARGO_PROFILE_DEV_DEBUG
OUT=$W/results.tsv; : > $OUT
t() { local s=$(date +%s.%N); "$@" >> $W/build.log 2>&1; local rc=$?; echo "$(echo "$(date +%s.%N) - $s" | bc) rc=$rc"; }
for app in b c2; do
 cd "${W:?}/$app"; T="/home/user/orm-bench-target/kpi-$app"; export CARGO_TARGET_DIR=$T; rm -rf "${T:?}"
 echo "$app dev-clean $(t cargo +1.98 build -j2 --bin blog-cli)" >> $OUT
 sleep 2; touch src/models/posts.rs
 echo "$app dev-touch-model $(t cargo +1.98 build -j2 --bin blog-cli)" >> $OUT
 echo "$app dev-noop $(t cargo +1.98 build -j2 --bin blog-cli)" >> $OUT
 echo "$app dev-size $(stat -c %s "$T/debug/blog-cli")" >> $OUT
 rm -rf "${T:?}/debug"
 echo "$app release-clean $(t cargo +1.98 build --release -j2 --bin blog-cli)" >> $OUT
 sleep 2; touch src/models/posts.rs
 echo "$app release-touch-model $(t cargo +1.98 build --release -j2 --bin blog-cli)" >> $OUT
 echo "$app release-size $(stat -c %s "$T/release/blog-cli")" >> $OUT
 cp "$T/release/blog-cli" "$W/blog-cli.$app"; strip -o "$W/blog-cli.$app.stripped" "$W/blog-cli.$app"
 echo "$app release-size-stripped $(stat -c %s "$W/blog-cli.$app.stripped")" >> $OUT
 rm -rf "${T:?}"
done
touch $W/DONE
