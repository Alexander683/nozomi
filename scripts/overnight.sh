#!/bin/bash
# Let Pi work on nozomi unattended, forever: one fresh Pi session per task.
#
#   scripts/overnight.sh
#
# Ctrl+C once:  graceful stop. The running session is stopped, a short
#               wrap-up session writes notes to TODO.md and commits what
#               is safe, leftover changes are stashed, everything is
#               pushed, and a summary is printed.
# Ctrl+C twice: stop everything immediately.
# `touch STOP`: graceful stop after the current session finishes.
#
# When TODO.md runs out of tasks, a planning session adds the next ones from
# the roadmap; two empty planning sessions in a row stop the run.
# Logs: logs/session-N.txt per session, logs/overnight.txt one line per event.

SESSION_LIMIT=$((3 * 3600))   # a single hung session is stopped after 3 hours
MAX_ATTEMPTS=3                 # 3 sessions in a row with no code commit: skip

cd "$(dirname "$0")/.." || exit 1
mkdir -p logs
[ -n "$(tail -c1 .gitignore)" ] && echo >> .gitignore   # end with a newline
grep -qxF '/logs' .gitignore || echo '/logs' >> .gitignore
grep -qxF '/STOP' .gitignore || echo '/STOP' >> .gitignore
rm -f STOP

PROMPT='Read AGENTS.md and TODO.md, then do the first unchecked task.
You are running unattended: nobody will answer questions, so never ask any.
When something is unclear, pick the most reasonable option, note it in
TODO.md and keep going. Start with `git status`: if a previous session left
uncommitted changes, finish that work or `git stash push -m "<what it was>"`.
Never run git push --force, git reset --hard or rm outside this repo, and
add no new dependencies. Commit and push as AGENTS.md rule 9 says. When the
task is done, check it off in TODO.md, commit, push, and stop. If you
cannot finish it, write what you tried and learned under the task in
TODO.md, commit whatever passes the rules in AGENTS.md, and stop.'

PLAN_PROMPT='Read AGENTS.md and TODO.md. TODO.md has no unchecked tasks left,
so this is a planning session: follow "## Planning Sessions" in AGENTS.md
and add the next 3 to 6 tasks. You are running unattended: nobody will
answer questions, so never ask any. Write no code. Commit, push, and stop.'

WRAPUP_PROMPT='The owner just stopped the overnight run, which interrupted
the session working on the first unchecked task in TODO.md. Do not start
or continue any work; only wrap up, in a few minutes:
1. Run `git status` and `git diff --stat`. If there are uncommitted changes
   and `scripts/test.sh` passes with them, commit them with a message that
   starts with "interrupted:". If it fails, leave them uncommitted.
2. Under "## Notes From Past Sessions" in TODO.md, write 2-4 lines: what
   the interrupted session was doing, how far it got and what is left. The
   end of its log is in the newest logs/session-*.txt file.
3. Commit TODO.md, push, and stop.'

# fd 3 is the real terminal. The Ctrl+C trap runs while a session's output
# is redirected to its log file, so log() must not use plain stdout.
exec 3>&1
log() {
  local line
  line="$(date '+%m-%d %H:%M') $*"
  echo "$line" >&3
  echo "$line" >> logs/overnight.txt
}

# --- Ctrl+C handling --------------------------------------------------------
# Bash makes background jobs ignore Ctrl+C, so Pi never sees it directly: the
# trap below decides what to stop, and stops Pi with SIGTERM.
STOPPING=0
CHILD=""
on_interrupt() {
  if [ "$STOPPING" -eq 0 ]; then
    STOPPING=1
    echo >&3
    log "Ctrl+C: stopping gracefully (Ctrl+C again to stop immediately)"
    [ -n "$CHILD" ] && { kill -TERM -- -"$CHILD" 2>/dev/null || kill -TERM "$CHILD" 2>/dev/null; }
  else
    echo >&3
    log "second Ctrl+C: stopping immediately, nothing saved"
    [ -n "$CHILD" ] && kill -9 -- -"$CHILD" 2>/dev/null
    [ -n "$CHILD" ] && pkill -9 -P "$CHILD" 2>/dev/null
    kill -9 $CHILD "$WATCHDOG" 2>/dev/null
    trap - EXIT
    exit 130
  fi
}
trap on_interrupt INT TERM
trap 'kill $WATCHDOG 2>/dev/null' EXIT

# Run a command in the background and wait for it, so a Ctrl+C can interrupt
# the wait and the trap can stop the command. Returns the command's status.
run() {
  timeout "$@" &
  CHILD=$!
  local status
  while true; do
    wait "$CHILD"
    status=$?
    kill -0 "$CHILD" 2>/dev/null || break
  done
  CHILD=""
  return "$status"
}

# Watchdog: whatever runs the tests, a test process over 2 GB is killed.
(
  trap '' INT
  while true; do
    for pid in $(pgrep -f 'target/debug/.*nozomi[a-z_]*-[0-9a-f]{16}'); do
      rss=$(ps -o rss= -p "$pid" 2>/dev/null | tr -d ' ')
      [ -n "$rss" ] && [ "$rss" -gt 2097152 ] && kill -9 "$pid" &&
        echo "$(date '+%m-%d %H:%M') watchdog: killed test process over 2 GB" >> logs/overnight.txt
    done
    sleep 1
  done
) &
WATCHDOG=$!

# Keep the Mac awake while this script runs (lid must stay open).
caffeinate -i -w $$ &

log "started (no time limit; Ctrl+C once to stop gracefully)"
START_COMMIT=$(git rev-parse HEAD)
START_TIME=$(date +%s)

# Commit whatever is there now, so the first session doesn't stash or lose it
# and every change made from here on is its own reviewable commit.
if [ -n "$(git status --porcelain)" ]; then
  git add -A && git commit -q -m "WIP: snapshot before the overnight run" &&
    log "committed a snapshot of the uncommitted work"
fi
n=$(ls logs/session-*.txt 2>/dev/null | wc -l | tr -d ' ')
sessions_run=0
no_progress=0
failed_plans=0

while [ "$STOPPING" -eq 0 ] && [ ! -e STOP ]; do
  # Wait for oMLX instead of burning sessions while it is down.
  until [ "$STOPPING" -eq 1 ] || curl -s -m 5 -o /dev/null http://127.0.0.1:8000/v1/models; do
    log "oMLX is not answering, retrying in 60 s"
    run 60 sleep 60
  done
  [ "$STOPPING" -eq 1 ] && break

  task=$(grep -m1 -E '^- \[ \]' TODO.md)
  if [ -z "$task" ]; then
    # Out of tasks: let the model plan the next ones from the roadmap.
    if [ "$failed_plans" -ge 2 ]; then
      log "two planning sessions in a row added no tasks, stopping"
      break
    fi
    n=$((n + 1)); sessions_run=$((sessions_run + 1))
    log "session $n: planning the next tasks"
    run "$SESSION_LIMIT" pi -p --thinking medium "$PLAN_PROMPT" > "logs/session-$n.txt" 2>&1
    git push -q origin HEAD 2>/dev/null || log "git push failed, will retry later"
    added=$(grep -cE '^- \[ \]' TODO.md)
    log "session $n planned $added new tasks, last commit: $(git log -1 --format=%s)"
    if [ "$added" -eq 0 ]; then failed_plans=$((failed_plans + 1)); else failed_plans=0; fi
    continue
  fi

  n=$((n + 1)); sessions_run=$((sessions_run + 1))
  before=$(git rev-parse HEAD)
  log "session $n: ${task:0:70}"
  run "$SESSION_LIMIT" pi -p --thinking medium "$PROMPT" > "logs/session-$n.txt" 2>&1
  status=$?
  [ "$STOPPING" -eq 1 ] && break
  [ "$status" -eq 124 ] && log "session $n hit the 3-hour limit"
  log "session $n ended (exit $status), last commit: $(git log -1 --format=%s)"
  # Backup push, in case the model forgot (never forced).
  git push -q origin HEAD 2>/dev/null || log "git push failed, will retry after the next session"

  # Progress means a commit that changed code. Some tasks (one doc section
  # per session) stay unchecked for many sessions on purpose, so the same
  # task coming up again is fine; only sessions that commit no code count.
  if [ "$(grep -m1 -E '^- \[ \]' TODO.md)" != "$task" ] ||
     ! git diff --quiet "$before" HEAD -- crates; then
    no_progress=0
  else
    no_progress=$((no_progress + 1))
    log "no code committed ($no_progress in a row)"
  fi
  if [ "$no_progress" -ge "$MAX_ATTEMPTS" ]; then
    log "giving up on a task after $MAX_ATTEMPTS sessions without progress: ${task:0:70}"
    awk -v l="$task" '!d && $0 == l { sub(/^- \[ \]/, "- [!]"); d = 1 } 1' \
      TODO.md > TODO.md.tmp && mv TODO.md.tmp TODO.md
    git commit -q -m "TODO: mark a task blocked after $MAX_ATTEMPTS sessions without progress" TODO.md
    no_progress=0
  fi
done

# --- Graceful shutdown -------------------------------------------------------
if [ "$STOPPING" -eq 1 ] && [ -n "$(git status --porcelain -- . ':!scripts' ':!AGENTS.md')" ]; then
  log "wrap-up session: notes and safe commits (up to 15 min; Ctrl+C to skip)"
  run 900 pi -p --thinking low "$WRAPUP_PROMPT" > "logs/session-$n-wrapup.txt" 2>&1
fi
if [ -n "$(git status --porcelain -- . ':!scripts' ':!AGENTS.md')" ]; then
  # Nothing is ever thrown away: unfinished changes go to the stash. The
  # owner's files (scripts/, AGENTS.md) stay put, so popping is always safe.
  git stash push -q -u -m "interrupted session $n: unfinished changes" -- . ':!scripts' ':!AGENTS.md' &&
    log "unfinished changes saved: git stash list (interrupted session $n)"
  printf '\n- Session %s was interrupted; its unfinished changes are in `git stash\n  list` ("interrupted session %s"). `git stash pop` to continue them.\n' \
    "$n" "$n" >> TODO.md
  git commit -q -m "TODO: note stashed changes from interrupted session $n" TODO.md
fi
git push -q origin HEAD 2>/dev/null && log "pushed to GitHub" || log "git push failed; run git push later"

# Summary
mins=$(( ($(date +%s) - START_TIME) / 60 ))
commits=$(git rev-list --count "$START_COMMIT"..HEAD)
tests=$(scripts/test.sh 2>/dev/null | grep -E '^SUMMARY' | sed 's/ Full log.*//')
log "stopped after $((mins / 60))h $((mins % 60))m: $sessions_run sessions, $commits commits"
log "tests: ${tests:-could not run}"
log "next unchecked task: $(grep -m1 -E '^- \[ \]' TODO.md | cut -c1-70)"
