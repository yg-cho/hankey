#!/bin/bash
# Measures salpi-bar's physical footprint before its menu was ever opened and after it
# was opened and closed, and its CPU with the menu closed. Each salpi binary given after
# the run count is measured the same way in tmux (100 x 30), interleaved run by run.
# Opens only the menu of the salpi-bar process it starts.
#
# usage: measure-bar.sh <salpi-bar> <output-dir> <runs> [<salpi> ...]
# needs: swiftc, tmux, footprint and vmmap (ship with macOS), Accessibility permission
set -u
BAR_BIN=${1:?path to salpi-bar binary}
OUT=${2:?output directory}
RUNS=${3:?number of runs}
shift 3
HERE=$(cd "$(dirname "$0")" && pwd)
SETTLE=15
WINDOW=30
mkdir -p "$OUT"
AX=$OUT/bar-ax
swiftc -O "$HERE/bar-ax.swift" -o "$AX" || exit 1

BAR=""
SESSION=""
cleanup() {
  if [ -n "$BAR" ]; then
    "$AX" close "$BAR" >/dev/null 2>&1
    kill "$BAR" 2>/dev/null
  fi
  if [ -n "$SESSION" ]; then tmux kill-session -t "$SESSION" 2>/dev/null; fi
  wait 2>/dev/null
}
trap cleanup EXIT

footprint_kb() {
  footprint -p "$1" -f bytes --noCategories 2>/dev/null |
    awk '{ for (i = 1; i <= NF; i++) if ($i == "Footprint:") { printf "%d", $(i + 1) / 1024; exit } }'
}
samples() { # <pid>: 5 footprint samples 2 s apart, KB
  local out=""
  for i in 1 2 3 4 5; do
    out="$out $(footprint_kb "$1")"
    [ "$i" -lt 5 ] && sleep 2
  done
  echo $out
}
median() { tr ' ' '\n' | grep . | sort -n | awk '{ a[NR] = $1 } END { print a[int((NR + 1) / 2)] }'; }
cpu_percent() { # <pid>: CPU time over $WINDOW s as percent of one core
  local a b
  a=$("$AX" cpu "$1")
  sleep $WINDOW
  b=$("$AX" cpu "$1")
  awk -v a="$a" -v b="$b" -v w=$WINDOW 'BEGIN { printf "%.2f", (b - a) / (w * 1e6) * 100 }'
}
measure() { # <label> <run> <pid>
  local s c
  s=$(samples "$3")
  c=$(cpu_percent "$3")
  footprint -p "$3" >"$OUT/$1-$2.footprint.txt" 2>&1
  vmmap --summary "$3" >"$OUT/$1-$2.vmmap.txt" 2>&1
  printf '%s run=%s footprint_kb=[%s] median_kb=%s cpu_%ss=%s%%\n' \
    "$1" "$2" "$s" "$(echo "$s" | median)" "$WINDOW" "$c"
}

echo "cores: $(sysctl -n hw.ncpu)"
echo "load before: $(uptime)"
for run in $(seq "$RUNS"); do
  "$BAR_BIN" --style bars 2>/dev/null &
  BAR=$!
  sleep $SETTLE
  measure bar-never-opened "$run" "$BAR"
  opened=no
  for _ in 1 2 3; do
    if "$AX" open "$BAR"; then
      opened=yes
      sleep 0.5
    fi
    "$AX" close "$BAR"
    [ $opened = yes ] && break
    sleep 1
  done
  sleep 5
  [ $opened = yes ] || echo "bar run=$run: menu did not open"
  measure bar-opened-closed "$run" "$BAR"
  kill "$BAR"
  wait "$BAR" 2>/dev/null
  BAR=""

  i=0
  for bin in "$@"; do
    i=$((i + 1))
    SESSION="salpi-measure-$$-$i"
    tmux new-session -d -s "$SESSION" -x 100 -y 30 "$bin"
    sleep $SETTLE
    measure "salpi$i" "$run" "$(tmux list-panes -t "$SESSION" -F '#{pane_pid}')"
    tmux kill-session -t "$SESSION"
    SESSION=""
  done
  echo "load after run $run: $(uptime)"
done
for i in $(seq $#); do echo "salpi$i = ${!i}"; done
