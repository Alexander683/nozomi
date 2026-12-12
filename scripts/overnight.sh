#!/bin/bash
# Let Pi work through TODO.md unattended: one fresh Pi session per task.
#
#   scripts/overnight.sh            run for up to 20 hours
#   HOURS=8 scripts/overnight.sh    run for up to 8 hours
#
# Stop it with Ctrl+C, or `touch STOP` in the repo (it stops after the
# current session). When TODO.md runs out of tasks, a planning session adds
# the next ones from the roadmap; two empty planning sessions in a row stop it.
# Logs: logs/session-N.txt, and a one-line-per-session summary in
# logs/overnight.txt.

HOURS=${HOURS:-20}
SESSION_LIMIT=$((3 * 3600))   # one Pi session may take at most 3 hours
MAX_ATTEMPTS=3                 # 3 sessions in a row with no code commit: skip

cd "$(dirname "$0")/.." || exit 1
mkdir -p logs
[ -n "$(tail -c1 .gitignore)" ] && echo >> .gitignore   # end with a newline
grep -qxF '/logs' .gitignore || echo '/logs' >> .gitignore
grep -qxF '/STOP' .gitignore || echo '/STOP' >> .gitignore
rm -f STOP
END=$(( $(date +%s) + HOURS * 3600 ))

PROMPT='Read AGENTS.md and TODO.md, then do the first unchecked task.
You are running unattended: nobody will answer questions, so never ask any.
When something is unclear, pick the most reasonable option, note it in
TODO.md and keep going. Start with `git status`: if a previous session left
uncommitted changes, finish that work or `git stash push -m "<what it was>"`.
Never run git push --force, git reset --hard or rm outside this repo, and
add no new dependencies. Commit and push as AGENTS.md rule 9 says. When the
task is done, check it off in TODO.md, commit, push, and stop. If you cannot finish it, write what you tried and learned under the
task in TODO.md, commit whatever passes the rules in AGENTS.md, and stop.'

PLAN_PROMPT='Read AGENTS.md and TODO.md. TODO.md has no unchecked tasks left,
so this is a planning session: follow "## Planning Sessions" in AGENTS.md
and add the next 3 to 6 tasks. You are running unattended: nobody will
answer questions, so never ask any. Write no code. Commit, push, and stop.'

log() { echo "$(date '+%m-%d %H:%M') $*" | tee -a logs/overnight.txt; }

# Watchdog: whatever runs the tests, a test process over 2 GB is killed.
(
  while true; do
    for pid in $(pgrep -f 'target/debug/.*azra[a-z_]*-[0-9a-f]{16}'); do
      rss=$(ps -o rss= -p "$pid" 2>/dev/null | tr -d ' ')
      [ -n "$rss" ] && [ "$rss" -gt 2097152 ] && kill -9 "$pid" &&
        echo "$(date '+%m-%d %H:%M') watchdog: killed test process over 2 GB" >> logs/overnight.txt
    done
    sleep 1
  done
) &
WATCHDOG=$!
trap 'kill $WATCHDOG 2>/dev/null; log "stopped"; exit' INT TERM EXIT

# Keep the Mac awake while this script runs (lid must stay open).
caffeinate -i -w $$ &

log "started, running for up to $HOURS hours"

# Commit whatever is there now, so the first session doesn't stash or lose it
# and every change made tonight is its own reviewable commit.
if [ -n "$(git status --porcelain)" ]; then
  git add -A && git commit -q -m "WIP: snapshot before the overnight run" &&
    log "committed a snapshot of the uncommitted work"
fi
n=$(ls logs/session-*.txt 2>/dev/null | wc -l | tr -d ' ')
no_progress=0
failed_plans=0

while [ "$(date +%s)" -lt "$END" ] && [ ! -e STOP ]; do
  # Wait for oMLX instead of burning sessions while it is down.
  until curl -s -m 5 -o /dev/null http://127.0.0.1:8000/v1/models; do
    log "oMLX is not answering, retrying in 60 s"
    sleep 60
  done

  task=$(grep -m1 -E '^- \[ \]' TODO.md)
  if [ -z "$task" ]; then
    # Out of tasks: let the model plan the next ones from the roadmap.
    if [ "$failed_plans" -ge 2 ]; then
      log "two planning sessions in a row added no tasks, stopping"
      break
    fi
    n=$((n + 1))
    log "session $n: planning the next tasks"
    timeout "$SESSION_LIMIT" pi -p --thinking medium "$PLAN_PROMPT" \
      > "logs/session-$n.txt" 2>&1
    git push -q origin HEAD 2>/dev/null || log "git push failed, will retry later"
    added=$(grep -cE '^- \[ \]' TODO.md)
    log "session $n planned $added new tasks, last commit: $(git log -1 --format=%s)"
    if [ "$added" -eq 0 ]; then
      failed_plans=$((failed_plans + 1))
    else
      failed_plans=0
    fi
    continue
  fi

  n=$((n + 1))
  before=$(git rev-parse HEAD)
  log "session $n: ${task:0:70}"
  timeout "$SESSION_LIMIT" pi -p --thinking medium "$PROMPT" \
    > "logs/session-$n.txt" 2>&1
  status=$?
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
