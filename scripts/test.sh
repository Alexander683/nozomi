#!/bin/bash
# Run azra's tests safely. Use this instead of `cargo test`.
#
#   scripts/test.sh                        all tests
#   scripts/test.sh lexer::                tests whose name contains `lexer::`
#   scripts/test.sh -- --skip tree::       after `--`: options for the test binary
#   scripts/test.sh -- --exact tree::tests::empty_node_is_lossless
#
# Guards: the run is killed after 60 s, or as soon as a test process uses
# more than 2 GB of memory. Either one means an infinite loop or unbounded
# recursion in the code. Find it by reading the code.

LIMIT_SECONDS=${AZRA_TEST_TIMEOUT:-60}
LIMIT_KB=$((2 * 1024 * 1024))

cd "$(dirname "$0")/.." || exit 1
LOG=target/last-test-run.txt
mkdir -p target

# Compile first, with a longer limit, so the 60 s only count the tests.
if ! timeout 300 cargo test -q -p azra_syntax --no-run > target/last-build.txt 2>&1; then
  grep -E -A14 '^error' target/last-build.txt | head -150
  echo
  echo "BUILD FAILED: fix the compile errors above first."
  echo "Full compiler output: target/last-build.txt"
  exit 1
fi

timeout "$LIMIT_SECONDS" cargo test -p azra_syntax "$@" > "$LOG" 2>&1 &
RUN=$!
killed_for_memory=0

while kill -0 "$RUN" 2>/dev/null; do
  for pid in $(pgrep -f 'target/debug/.*azra[a-z_]*-[0-9a-f]{16}'); do
    rss=$(ps -o rss= -p "$pid" 2>/dev/null | tr -d ' ')
    if [ -n "$rss" ] && [ "$rss" -gt "$LIMIT_KB" ]; then
      kill -9 "$pid"
      killed_for_memory=1
    fi
  done
  sleep 0.5
done
wait "$RUN"
status=$?

# Show the result without the noise: passing tests, cargo progress lines and
# compiler warnings (blocks that start with `warning` and end at a blank line).
awk '/^warning/ { skip = 1 } skip && /^$/ { skip = 0; next } !skip' "$LOG" |
  grep -vE '^test .* \.\.\. ok$|^running [0-9]+ tests?$|^$|^ *(Finished|Running|Compiling) ' |
  tail -80

echo
if [ "$killed_for_memory" -eq 1 ]; then
  echo "KILLED: a test used more than 2 GB of memory. Something keeps"
  echo "allocating in a loop. Don't re-run it unchanged; read the code."
elif [ "$status" -eq 124 ]; then
  echo "TIMED OUT after ${LIMIT_SECONDS}s: a test never finishes (infinite loop)."
  echo "Find which with: scripts/test.sh -- --exact <name>. Then read its code."
elif grep -q "overflowed its stack" "$LOG"; then
  echo "STACK OVERFLOW (named above): recursion that never stops, usually a"
  echo "parse function that calls itself without consuming a token. It aborts"
  echo "the whole run, so tests after it never ran. Skip it with"
  echo "-- --skip <name> to see the rest."
fi
passed=$(grep -cE '^test .* \.\.\. ok$' "$LOG")
failed=$(grep -cE '^test .* \.\.\. FAILED$' "$LOG")
echo "SUMMARY: $passed passed, $failed failed (exit $status). Full log: $LOG"
exit "$status"
