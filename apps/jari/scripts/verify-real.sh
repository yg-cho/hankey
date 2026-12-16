#!/bin/bash
# Drives the real jari binary against a test window that this script opens, and reads
# every frame back through the Accessibility API. Every action names the test window's
# pid; the hotkey check registers only temporary F13-F17 combinations from a temp file.
# The menu checks read and press only the status item of the jari run this script starts.
#
# usage: verify-real.sh <path-to-jari>
# needs: swiftc (Xcode or Command Line Tools), footprint (ships with macOS), 2 displays;
# with one display the display-move checks are skipped and the result says so
set -u
BIN=${1:?path to jari binary}
HERE=$(cd "$(dirname "$0")" && pwd)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/jari-verify.XXXXXX")
WINDOW_SECONDS=240
fail=0
checks=0
skipped=0
pass() { echo "PASS  $1"; checks=$((checks + 1)); }
bad() { echo "FAIL  $1"; fail=1; checks=$((checks + 1)); }
skip() { echo "SKIP  $1 (needs a second display)"; skipped=$((skipped + 1)); }

WIN=""
RUN=""
IDLE=""
FACELESS=""
cleanup() {
  [ -n "$RUN" ] && kill "$RUN" 2>/dev/null
  [ -n "$FACELESS" ] && kill "$FACELESS" 2>/dev/null
  [ -n "$WIN" ] && kill "$WIN" 2>/dev/null
  [ -n "$IDLE" ] && kill "$IDLE" 2>/dev/null
  wait 2>/dev/null
  rm -rf "$TMP"
}
trap cleanup EXIT

for helper in testwin bar-ax; do
  if ! swiftc -O "$HERE/$helper.swift" -o "$TMP/$helper" 2>"$TMP/swiftc.log"; then
    cat "$TMP/swiftc.log"
    echo "RESULT: some checks FAILED ($helper helper did not build)"
    exit 1
  fi
done
AXH="$TMP/bar-ax"
if ! "$BIN" check; then
  echo "RESULT: some checks FAILED (no Accessibility permission)"
  exit 1
fi

# "x y w h" of display $1's visible frame from `jari screens`
visible() { "$BIN" screens | awk -v i="$1" '$1 == i { print $8, $9, $10, $11 }'; }
V0=$(visible 0)
V1=$(visible 1)
echo "display 0 visible: $V0"
echo "display 1 visible: ${V1:-none}"

# r <x> <y> <w> <h>: each argument is an awk expression over the numbers below.
r() { awk "BEGIN { printf \"%.10g %.10g %.10g %.10g\", $1, $2, $3, $4 }"; }
# Spectacle's lengths for a visible frame: halves, thirds and two thirds, floored.
lengths() {
  read -r X Y W H <<<"$1"
  HW=$(awk "BEGIN { print int($W / 2) }")
  TW=$(awk "BEGIN { print int($W / 3) }")
  TTW=$(awk "BEGIN { print int($W * 2 / 3) }")
  HH=$(awk "BEGIN { print int($H / 2) }")
  TH=$(awk "BEGIN { print int($H / 3) }")
  TTH=$(awk "BEGIN { print int($H * 2 / 3) }")
  UP=$(awk "BEGIN { print $Y + $HH + ($H % 2) }")
}
same() {
  awk -v a="$1" -v b="$2" 'BEGIN { n = split(a, p, " "); split(b, q, " ");
    if (n != 4) exit 1; for (i = 1; i <= 4; i++) if (p[i] + 0 != q[i] + 0) exit 1 }'
}
frame() { "$BIN" frame --pid "$WIN" 2>&1; }
# phys_footprint in KB; the default output rounds to whole MB above 10 MB
footprint_kb() { footprint -f bytes -p "$1" 2>/dev/null | awk '/phys_footprint:/ { printf "%d", $2 / 1024; exit }'; }
# footprint_budget <pid> <label> <budget KB>: five samples 2 s apart, checks the largest
footprint_budget() {
  local pid=$1 label=$2 budget=$3 max_kb=0 kb i
  for i in 1 2 3 4 5; do
    kb=$(footprint_kb "$pid")
    [ "$kb" -gt "$max_kb" ] && max_kb=$kb
    echo "$label sample $i: footprint $kb KB; rss $(ps -o rss= -p "$pid" | tr -d ' ') KB"
    [ "$i" -lt 5 ] && sleep 2
  done
  if [ "$max_kb" -gt 0 ] && [ "$max_kb" -le "$budget" ]; then
    pass "$label footprint at most $((budget / 1024)) MB (max $max_kb KB)"
  else
    bad "$label footprint at most $((budget / 1024)) MB (max $max_kb KB)"
  fi
}
# act <label> <expected frame> <action>...
act() {
  local label=$1 want=$2
  shift 2
  local err got
  err=$("$BIN" do "$@" --pid "$WIN" 2>&1)
  got=$(frame)
  if same "$got" "$want"; then
    pass "$label: $got"
  else
    bad "$label: want $want, got $got ${err:+($err)}"
  fi
}

"$TMP/testwin" window "$WINDOW_SECONDS" 400 300 600 400 &
WIN=$!
for _ in $(seq 1 25); do "$BIN" frame --pid "$WIN" >/dev/null 2>&1 && break; sleep 0.2; done
echo "test window pid $WIN, frame $(frame)"

lengths "$V0"
W0=$W
H0=$H
HW0=$HW
HH0=$HH
echo "== frontmost app lookup (read-only, whichever app is frontmost right now)"
if front=$("$BIN" frame 2>&1) && [[ "$front" =~ ^-?[0-9.]+\ -?[0-9.]+\ [0-9.]+\ [0-9.]+$ ]]; then
  pass "jari frame without --pid reads the frontmost window ($front)"
else
  bad "jari frame without --pid reads the frontmost window: $front"
fi

echo "== halves and quarters repeat 1/2 -> 2/3 -> 1/3 -> 1/2 (display 0)"
act "left-half 1/2" "$(r "$X" "$Y" "$HW" "$H")" left-half
act "left-half 2/3" "$(r "$X" "$Y" "$TTW" "$H")" left-half
act "left-half 1/3" "$(r "$X" "$Y" "$TW" "$H")" left-half
act "left-half back to 1/2" "$(r "$X" "$Y" "$HW" "$H")" left-half
act "right-half 1/2" "$(r "$X+$HW" "$Y" "$HW" "$H")" right-half
act "right-half 2/3" "$(r "$X+$W-$TTW" "$Y" "$TTW" "$H")" right-half
act "right-half 1/3" "$(r "$X+$W-$TW" "$Y" "$TW" "$H")" right-half
act "top-half 1/2" "$(r "$X" "$UP" "$W" "$HH")" top-half
act "top-half 2/3" "$(r "$X" "$Y+$H-$TTH" "$W" "$TTH")" top-half
act "top-half 1/3" "$(r "$X" "$Y+$H-$TH" "$W" "$TH")" top-half
act "bottom-half 1/2" "$(r "$X" "$Y" "$W" "$HH")" bottom-half
act "bottom-half 2/3" "$(r "$X" "$Y" "$W" "$TTH")" bottom-half
act "bottom-half 1/3" "$(r "$X" "$Y" "$W" "$TH")" bottom-half
act "upper-left 1/2" "$(r "$X" "$UP" "$HW" "$HH")" upper-left
act "upper-left 2/3" "$(r "$X" "$UP" "$TTW" "$HH")" upper-left
act "upper-left 1/3" "$(r "$X" "$UP" "$TW" "$HH")" upper-left
act "upper-right 1/2" "$(r "$X+$HW" "$UP" "$HW" "$HH")" upper-right
act "upper-right 2/3" "$(r "$X+$W-$TTW" "$UP" "$TTW" "$HH")" upper-right
act "upper-right 1/3" "$(r "$X+$W-$TW" "$UP" "$TW" "$HH")" upper-right
act "lower-right 1/2" "$(r "$X+$HW" "$Y" "$HW" "$HH")" lower-right
act "lower-right 2/3" "$(r "$X+$W-$TTW" "$Y" "$TTW" "$HH")" lower-right
act "lower-right 1/3" "$(r "$X+$W-$TW" "$Y" "$TW" "$HH")" lower-right
act "lower-left 1/2" "$(r "$X" "$Y" "$HW" "$HH")" lower-left
act "lower-left 2/3" "$(r "$X" "$Y" "$TTW" "$HH")" lower-left
act "lower-left 1/3" "$(r "$X" "$Y" "$TW" "$HH")" lower-left

echo "== thirds: three columns, then three rows, then around again"
act "next-third column 1" "$(r "$X" "$Y" "$TW" "$H")" lower-left next-third
act "next-third column 2" "$(r "$X+$TW" "$Y" "$TW" "$H")" next-third
act "next-third column 3" "$(r "$X+2*$TW" "$Y" "$TW" "$H")" next-third
act "next-third row 1" "$(r "$X" "$Y+$H-$TH" "$W" "$TH")" next-third
act "next-third row 2" "$(r "$X" "$Y+$H-2*$TH" "$W" "$TH")" next-third
act "next-third row 3" "$(r "$X" "$Y+$H-3*$TH" "$W" "$TH")" next-third
act "next-third wraps to column 1" "$(r "$X" "$Y" "$TW" "$H")" next-third
act "previous-third wraps to row 3" "$(r "$X" "$Y+$H-3*$TH" "$W" "$TH")" previous-third
act "previous-third row 2" "$(r "$X" "$Y+$H-2*$TH" "$W" "$TH")" previous-third

echo "== fullscreen, center, larger, smaller"
act "fullscreen" "$V0" fullscreen
act "smaller from fullscreen shrinks around the center" "$(r "$X+15" "$Y+15" "$W-30" "$H-30")" smaller
act "smaller again" "$(r "$X+30" "$Y+30" "$W-60" "$H-60")" smaller
act "larger" "$(r "$X+15" "$Y+15" "$W-30" "$H-30")" larger
act "center keeps the size" "$(r "$X+int($W/2)-int($HW/2)" "$Y+int($H/2)-int($HH/2)" "$HW" "$HH")" lower-left center
CENTERED0=$(frame)

echo "== display moves"
if [ -n "$V1" ]; then
  lengths "$V1"
  act "next-display centers a window that fits" "$(r "$X+int($W/2)-int($HW0/2)" "$Y+int($H/2)-int($HH0/2)" "$HW0" "$HH0")" next-display
  act "previous-display brings it back centered" "$CENTERED0" previous-display
  act "next-display from fullscreen on display 0 (fits)" "$(r "$X+int($W/2)-int($W0/2)" "$Y+int($H/2)-int($H0/2)" "$W0" "$H0")" fullscreen next-display
  act "fullscreen on display 1" "$V1" fullscreen
  act "previous-display with a window too big fills display 0" "$V0" previous-display
else
  for label in "next-display centers" "previous-display back" "next-display from fullscreen" \
    "fullscreen on display 1" "previous-display too big"; do skip "$label"; done
fi

echo "== undo and redo (one jari do process holds the history)"
lengths "$V0"
LEFT=$(r "$X" "$Y" "$HW" "$H")
RIGHT=$(r "$X+$HW" "$Y" "$HW" "$H")
act "undo returns to the frame before the last move" "$LEFT" left-half right-half undo
act "redo reapplies it" "$RIGHT" left-half right-half undo redo
act "two undos go back two moves" "$CENTERED0" lower-left center left-half right-half undo undo
before=$(frame)
err=$("$BIN" do undo --pid "$WIN" 2>&1)
code=$?
if [ "$code" -eq 1 ] && same "$(frame)" "$before" && [[ $err == *"되돌릴 이동 없음"* ]]; then
  pass "undo with no history exits 1 and leaves the window ($err)"
else
  bad "undo with no history: exit $code, $err"
fi

cat >"$TMP/keys.json" <<'EOF'
[
  { "shortcut_name" : "MoveToLeftHalf", "shortcut_key_binding" : "ctrl+alt+shift+cmd+f13" },
  { "shortcut_name" : "MoveToRightHalf", "shortcut_key_binding" : "ctrl+alt+shift+cmd+f14" },
  { "shortcut_name" : "UndoLastMove", "shortcut_key_binding" : "ctrl+alt+shift+cmd+f15" },
  { "shortcut_name" : "RedoLastMove", "shortcut_key_binding" : "ctrl+alt+shift+cmd+f16" },
  { "shortcut_name" : "MoveToNextDisplay", "shortcut_key_binding" : "ctrl+alt+shift+cmd+f17" }
]
EOF
# registered <log> <pid>: waits for jari run to report its shortcuts
registered() {
  for _ in $(seq 1 25); do grep -q "등록" "$1" && break; sleep 0.2; done
  if grep -q "단축키 5개 등록" "$1"; then
    pass "jari run registered 5 shortcuts (pid $2)"
  else
    bad "jari run registered 5 shortcuts: $(cat "$1")"
  fi
}
# press <label> <expected frame> <F-key code> <config name logged by jari run>, reading $LOG;
# exactly one log line per key press, so nothing else handles the key a second time
press() {
  local label=$1 want=$2 code=$3 name=$4 got lines now
  lines=$(grep -c "^$name " "$LOG")
  "$TMP/testwin" key "$code" ctrl alt shift cmd
  for _ in $(seq 1 15); do
    [ "$(grep -c "^$name " "$LOG")" -gt "$lines" ] && break
    sleep 0.1
  done
  sleep 0.3
  now=$(grep -c "^$name " "$LOG")
  got=$(frame)
  if [ "$now" -eq $((lines + 1)) ] && same "$got" "$want"; then
    pass "$label: jari run logged $name once, frame $got"
  else
    bad "$label: want $want once, got $got, $((now - lines)) log lines; log: $(tail -1 "$LOG")"
  fi
}

echo "== jari run --faceless: hotkeys, no menu bar item"
"$BIN" run --faceless --pid "$WIN" --config "$TMP/keys.json" >"$TMP/faceless.log" 2>&1 &
FACELESS=$!
LOG="$TMP/faceless.log"
registered "$LOG" "$FACELESS"
out=$("$AXH" title "$FACELESS" 2>&1)
code=$?
if [ "$code" -eq 1 ] && [[ $out == *"has no status item"* ]]; then
  pass "--faceless shows no status item ($out)"
else
  bad "--faceless shows no status item: exit $code, $out"
fi
lengths "$V0"
press "--faceless F13 left half" "$(r "$X" "$Y" "$HW" "$H")" 105 MoveToLeftHalf
footprint_budget "$FACELESS" "--faceless idle" 10240
kill "$FACELESS" 2>/dev/null
wait "$FACELESS" 2>/dev/null
FACELESS=""

echo "== hotkeys through jari run with its menu bar item (temporary ctrl+alt+shift+cmd+F13..F17)"
"$BIN" do fullscreen --pid "$WIN"
"$BIN" run --pid "$WIN" --config "$TMP/keys.json" >"$TMP/run.log" 2>&1 &
RUN=$!
LOG="$TMP/run.log"
# Now and then an outside event wakes idle AppKit apps at the same moment, hotkeys or
# not; this idle AppKit app gets the same wakeups, so the CPU check counts what jari adds.
"$TMP/testwin" idle "$WINDOW_SECONDS" &
IDLE=$!
registered "$LOG" "$RUN"
echo "footprint right after registering, before any press: $(footprint_kb "$RUN") KB"
title=$("$AXH" title "$RUN" 2>&1)
if [ "$title" = "◧" ]; then
  pass "status item of jari run shows ◧"
else
  bad "status item of jari run shows ◧: $title"
fi
lengths "$V0"
press "F13 left half" "$(r "$X" "$Y" "$HW" "$H")" 105 MoveToLeftHalf
press "F13 again repeats to 2/3" "$(r "$X" "$Y" "$TTW" "$H")" 105 MoveToLeftHalf
press "F14 right half" "$(r "$X+$HW" "$Y" "$HW" "$H")" 107 MoveToRightHalf
press "F15 undo" "$(r "$X" "$Y" "$TTW" "$H")" 113 UndoLastMove
press "F16 redo" "$(r "$X+$HW" "$Y" "$HW" "$H")" 106 RedoLastMove
if [ -n "$V1" ]; then
  lengths "$V1"
  press "F17 next display" "$(r "$X+int($W/2)-int($HW0/2)" "$Y+int($H/2)-int($H0/2)" "$HW0" "$H0")" 64 MoveToNextDisplay
else
  skip "F17 next display"
fi
footprint_budget "$RUN" "menu never opened" 14336

echo "== menu of jari run"
K=ctrl+alt+shift+cmd
expected_rows() {
  printf '%s\t%s\t1\n' 가운데 "" 전체 ""
  echo -
  printf '%s\t%s\t1\n' "왼쪽 절반" "$K+f13" "오른쪽 절반" "$K+f14" "위 절반" "" "아래 절반" ""
  echo -
  printf '%s\t%s\t1\n' "왼쪽 위" "" "왼쪽 아래" "" "오른쪽 위" "" "오른쪽 아래" ""
  echo -
  printf '%s\t%s\t1\n' "다음 디스플레이" "$K+f17" "이전 디스플레이" ""
  echo -
  printf '%s\t%s\t1\n' "다음 3등분" "" "이전 3등분" ""
  echo -
  printf '%s\t%s\t1\n' 크게 "" 작게 ""
  echo -
  printf '%s\t%s\t1\n' 되돌리기 "$K+f15" "다시 실행" "$K+f16"
  echo -
  printf '%s\t\t0\n' "손쉬운 사용 권한 있음"
  echo -
  printf '%s\t\t1\n' "설정 파일 열기" 종료
}
expected_rows >"$TMP/rows.want"
if "$AXH" open "$RUN"; then
  "$AXH" rows "$RUN" >"$TMP/rows.got" 2>&1
  "$AXH" close "$RUN"
fi
sed 's/^/  /' "$TMP/rows.got"
actions_got=$(head -24 "$TMP/rows.got" | grep -vc '^-$')
if diff <(head -24 "$TMP/rows.want") <(head -24 "$TMP/rows.got") >/dev/null; then
  pass "menu has the $actions_got action rows in Spectacle's groups, with the temp config's shortcuts"
else
  bad "menu action rows: $(diff <(head -24 "$TMP/rows.want") <(head -24 "$TMP/rows.got") | tr '\n' ' ')"
fi
if diff <(tail -n +25 "$TMP/rows.want") <(tail -n +25 "$TMP/rows.got") >/dev/null; then
  pass "menu ends with the permission state, 설정 파일 열기 and 종료 (no 권한 요청… when trusted)"
else
  bad "menu end rows: $(diff <(tail -n +25 "$TMP/rows.want") <(tail -n +25 "$TMP/rows.got") | tr '\n' ' ')"
fi

# choose <label> <expected frame> <row title> <config name logged by jari run>
choose() {
  local label=$1 want=$2 row=$3 name=$4 got lines now
  lines=$(grep -c "^$name " "$LOG")
  "$AXH" open "$RUN" && "$AXH" press "$RUN" "$row"
  for _ in $(seq 1 15); do
    [ "$(grep -c "^$name " "$LOG")" -gt "$lines" ] && break
    sleep 0.1
  done
  "$AXH" close "$RUN"
  now=$(grep -c "^$name " "$LOG")
  got=$(frame)
  if [ "$now" -eq $((lines + 1)) ] && same "$got" "$want"; then
    pass "$label: jari run logged $name once, frame $got"
  else
    bad "$label: want $want once, got $got, $((now - lines)) log lines; log: $(tail -1 "$LOG")"
  fi
}
lengths "${V1:-$V0}"
choose "menu row 왼쪽 절반 (bound to F13)" "$(r "$X" "$Y" "$HW" "$H")" "왼쪽 절반" MoveToLeftHalf
choose "menu row 전체 (no shortcut)" "${V1:-$V0}" "전체" MoveToFullscreen
echo "jari run log:"
sed 's/^/  /' "$TMP/run.log"

echo "== idle resource use of jari run (test window closed)"
kill "$WIN" 2>/dev/null
wait "$WIN" 2>/dev/null
WIN=""
sleep 2
footprint_budget "$RUN" "menu opened and closed" 20480
c0=$("$TMP/testwin" cpu "$RUN")
i0=$("$TMP/testwin" cpu "$IDLE")
sleep 30
c1=$("$TMP/testwin" cpu "$RUN")
i1=$("$TMP/testwin" cpu "$IDLE")
grew=$((c1 - c0))
idle_grew=$((i1 - i0))
echo "cpu time: $c0 us -> $c1 us over 30 s (+$grew us; spec budget: no growth)"
echo "idle AppKit app over the same 30 s: +$idle_grew us"
if [ $((grew - idle_grew)) -lt 1000 ]; then
  pass "CPU time beyond an idle AppKit app under 1 ms over 30 s (jari +$grew us, idle app +$idle_grew us)"
else
  bad "CPU time beyond an idle AppKit app under 1 ms over 30 s (jari +$grew us, idle app +$idle_grew us)"
fi
kill "$RUN" "$IDLE" 2>/dev/null
wait "$RUN" "$IDLE" 2>/dev/null
RUN=""
IDLE=""

echo
echo "$checks checks, $skipped skipped"
if [ "$fail" -ne 0 ]; then
  echo "RESULT: some checks FAILED"
  exit 1
elif [ "$skipped" -ne 0 ]; then
  echo "RESULT: all run checks passed, $skipped skipped (needs a second display)"
  exit 2
fi
echo "RESULT: all checks passed"
