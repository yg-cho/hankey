#!/bin/bash
# Drives the real salpi binary inside tmux and checks what a user would see.
# Signals go only to `sleep` processes that this script starts.
#
# usage: verify-tui.sh <path-to-salpi> <output-dir>
# needs: tmux, footprint (ships with macOS)
set -u
BIN=${1:?path to salpi binary}
OUT=${2:?output directory for screen captures}
mkdir -p "$OUT"
S="salpi-verify-$$"
fail=0
pass() { echo "PASS  $1"; }
bad() { echo "FAIL  $1"; fail=1; }
check() { local name=$1; shift; if "$@" >/dev/null 2>&1; then pass "$name"; else bad "$name"; fi; }
keys() { tmux send-keys -t "$S" "$@"; }
screen() { tmux capture-pane -t "$S" -p >"$OUT/$1.txt"; }
has() { grep -q -- "$2" "$OUT/$1.txt"; }
state() { ps -o state= -p "$1" 2>/dev/null | cut -c1; }
stopped() { [ "$(state "$1")" = T ]; }
running() { local s; s=$(state "$1"); [ -n "$s" ] && [ "$s" != T ] && [ "$s" != Z ]; }
gone() { local s; s=$(state "$1"); [ -z "$s" ] || [ "$s" = Z ]; }

sleep 98765 &
V=$!
sleep 98766 &
V2=$!
cleanup() {
  kill -CONT "$V" "$V2" 2>/dev/null
  kill "$V" "$V2" 2>/dev/null
  tmux kill-session -t "$S" 2>/dev/null
}
trap cleanup EXIT

# Start salpi from a plain shell so the terminal state after quit can be checked.
tmux new-session -d -s "$S" -x 100 -y 30 "bash --norc --noprofile"
sleep 0.5
keys -l "$BIN; echo EXIT=\$?"
keys Enter
sleep 4
PANE=$(tmux list-panes -t "$S" -F '#{pane_pid}')
SP=$(pgrep -x salpi -P "$PANE" | head -1)
if [ -z "$SP" ]; then
  bad "salpi is running under the tmux shell"
  screen 00-not-running
  exit 1
fi
pass "salpi is running (pid $SP)"

# Only one row, and it is the victim, before any control key is sent.
only_victim() { # <capture-name> <pid>
  has "$1" "프로세스 1개" && grep -Eq "^│ +$2 +sleep " "$OUT/$1.txt"
}
filter_to() { # <pid>
  keys Escape
  keys /
  keys -l "$1"
  keys Enter
  sleep 3
}

echo "== screen"
screen 01-main
for word in CPU MEM DISK NET "프로세스" "PID" "압력" "받기" "보내기" "읽기" "쓰기"; do
  check "main screen shows $word" has 01-main "$word"
done
check "main screen lists at least 10 process rows" \
  test "$(grep -Ec '^│ +[0-9]+ ' "$OUT/01-main.txt")" -ge 10
tmux capture-pane -t "$S" -p -e >"$OUT/01-main-ansi.txt"
check "current row is highlighted (reverse video)" grep -q $'\x1b\\[7m' "$OUT/01-main-ansi.txt"

echo "== unmoved selection: an action must ask first"
filter_to "$V"
screen 02-filter
if ! only_victim 02-filter "$V"; then
  bad "filter by pid leaves only the victim row (stopping before any control key)"
  exit 1
fi
pass "filter by pid leaves only the victim row"
keys z
sleep 1
screen 03-z-unmoved
if has 03-z-unmoved "sleep($V)" && ! stopped "$V"; then
  pass "z on an unmoved selection shows a confirm dialog naming sleep($V) and sends nothing yet"
  keys n
  sleep 0.5
  check "n cancels: victim is still running" running "$V"
else
  bad "z on an unmoved selection shows a confirm dialog naming sleep($V) and sends nothing yet"
  keys c # undo: the selection can only be the victim row
  sleep 1
fi

echo "== moved selection: suspend, resume, terminate"
keys j # pins the selection to the only row
sleep 0.3
screen 04-pinned
if ! only_victim 04-pinned "$V"; then
  bad "still only the victim row before control keys"
  exit 1
fi
keys z
sleep 1
check "z suspends the victim (ps state T)" stopped "$V"
screen 05-z
check "status line reports the suspend" has 05-z "sleep($V) 일시 정지 완료"
sleep 2.5
screen 06-z-refreshed
check "table shows the victim as 정지" grep -Eq "^│ +$V +sleep .*정지" "$OUT/06-z-refreshed.txt"
keys c
sleep 1
check "c resumes the victim" running "$V"
keys x
sleep 0.5
screen 07-x-confirm
check "x shows a confirm dialog naming sleep($V)" has 07-x-confirm "sleep($V)"
check "x sends nothing before y" running "$V"
keys n
sleep 0.5
check "n cancels the terminate" running "$V"
keys x
sleep 0.3
keys y
sleep 1
check "x then y terminates the victim" gone "$V"
wait "$V" 2>/dev/null
check "victim died from SIGTERM (exit 143)" test $? -eq 143
screen 08-x-done
check "status line reports the terminate" has 08-x-done "sleep($V) 종료 요청 완료"

echo "== force kill a second victim"
filter_to "$V2"
screen 09-filter2
if only_victim 09-filter2 "$V2"; then
  pass "filter by pid leaves only the second victim row"
  keys j
  keys K
  sleep 0.5
  screen 10-K-confirm
  check "K shows a confirm dialog naming sleep($V2)" has 10-K-confirm "sleep($V2)"
  keys y
  sleep 1
  check "K then y kills the second victim" gone "$V2"
  wait "$V2" 2>/dev/null
  check "second victim died from SIGKILL (exit 137)" test $? -eq 137
else
  bad "filter by pid leaves only the second victim row"
fi
keys Escape
sleep 0.5

echo "== memory column is the physical footprint"
to_kb() { awk -v v="$1" -v u="$2" 'BEGIN { if (u == "GB") v *= 1048576; else if (u == "MB") v *= 1024; else if (u == "B") v /= 1024; printf "%d", v }'; }
within15() { awk -v a="$1" -v b="$2" 'BEGIN { d = a - b; if (d < 0) d = -d; exit !(b > 0 && d / b <= 0.15) }'; }
filter_to "$SP"
screen 11-self
read -r shown_v shown_u < <(grep -E "^│ +$SP +salpi " "$OUT/11-self.txt" | awk '{ print $(NF-2), $(NF-1) }')
read -r fp_v fp_u < <(footprint -p "$SP" 2>/dev/null | grep -Eo 'Footprint: [0-9.]+ [KMG]?B' | head -1 | awk '{ print $2, $3 }')
shown_kb=$(to_kb "${shown_v:-0}" "${shown_u:-KB}")
fp_kb=$(to_kb "${fp_v:-0}" "${fp_u:-KB}")
echo "salpi shows ${shown_v:-?} ${shown_u:-} for itself; footprint ${fp_v:-?} ${fp_u:-}; rss $(ps -o rss= -p "$SP" | tr -d ' ') KB"
check "shown memory is within 15% of the footprint" within15 "$shown_kb" "$fp_kb"
keys Escape
sleep 0.5

echo "== resource use of salpi itself (100x30, 1 s interval)"
screen 11-before-measure
echo "process rows on screen title: $(grep -o '프로세스 [0-9]*개[^─]*' "$OUT/11-before-measure.txt" | head -1)"
echo "total processes on the machine: $(ps -A -o pid= | wc -l | tr -d ' ')"
for i in 1 2 3 4 5; do
  fp=$(footprint -p "$SP" 2>/dev/null | grep -Eo 'Footprint: [0-9.]+ [KMG]B' | head -1)
  [ -z "$fp" ] && fp=$(vmmap --summary "$SP" 2>/dev/null | grep -E '^Physical footprint:' | head -1)
  rss=$(ps -o rss= -p "$SP" | tr -d ' ')
  echo "sample $i: ${fp:-footprint unavailable}; rss ${rss} KB"
  sleep 2
done
echo "cpu samples (top, 2 s apart, first sample is not a rate):"
top -l 6 -s 2 -pid "$SP" -stats pid,cpu,mem 2>/dev/null | grep -E "^ *$SP " | sed 's/^/  /'

echo "== small screens"
tmux resize-window -t "$S" -x 60 -y 10
sleep 1.5
screen 12-mini
check "60x10 keeps the four tiles" bash -c "grep -q CPU '$OUT/12-mini.txt' && grep -q MEM '$OUT/12-mini.txt' && grep -q DISK '$OUT/12-mini.txt' && grep -q NET '$OUT/12-mini.txt'"
check "60x10 hides the process table" bash -c "! grep -q '사용자' '$OUT/12-mini.txt'"
tmux resize-window -t "$S" -x 30 -y 6
sleep 1.5
screen 13-tiny
check "30x6 asks for a bigger window" has 13-tiny "창을 키워"
tmux resize-window -t "$S" -x 100 -y 30
sleep 1.5

echo "== quit"
keys q
sleep 1
check "salpi exited after q" bash -c "! kill -0 $SP"
keys -l "echo RESTORED_\$((40+2))"
keys Enter
sleep 0.5
screen 14-after-quit
check "exit code 0" has 14-after-quit "EXIT=0"
check "shell is usable after quit (echo works, cooked mode)" has 14-after-quit "RESTORED_42"

echo
if [ "$fail" -eq 0 ]; then echo "RESULT: all checks passed"; else echo "RESULT: some checks FAILED"; fi
exit "$fail"
