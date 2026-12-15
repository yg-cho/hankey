#!/bin/bash
# Drives the real salpi-bar binary through the Accessibility API. It reads and presses
# only the status item and menu of the salpi-bar processes it starts, and signals only the
# `yes` processes it starts: every press first checks that the item's own title names
# one of their pids. Every run passes --style, so the saved style is never read or written.
#
# usage: verify-bar.sh <path-to-salpi-bar>
# needs: swiftc (Xcode or Command Line Tools), Accessibility permission for this shell
set -u
BIN=${1:?path to salpi-bar binary}
HERE=$(cd "$(dirname "$0")" && pwd)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/salpi-bar-verify.XXXXXX")
AX=$TMP/bar-ax
CPU_TOP="CPU 상위"
STOPPED="일시 정지됨"
checks=0
failed=0
pass() { echo "PASS  $1"; checks=$((checks + 1)); }
bad() { echo "FAIL  $1"; failed=$((failed + 1)); checks=$((checks + 1)); }
check() { local name=$1; shift; if "$@" >/dev/null 2>&1; then pass "$name"; else bad "$name"; fi; }

BARS_RE='^(▁|▂|▃|▄|▅|▆|▇|█) (▁|▂|▃|▄|▅|▆|▇|█)$'
NUMBERS_RE='^( [0-9]|[1-9][0-9]|100) ( [0-9]|[1-9][0-9]|100)$'
TEXT_RE='^!?CPU ( [0-9]|[1-9][0-9]|100)%  MEM ( [0-9]|[1-9][0-9]|100)%$'

BAR=""
ONCE=""
Y1=""
Y2=""
cleanup() {
  if [ -n "$BAR" ]; then "$AX" close "$BAR" >/dev/null 2>&1; fi
  for p in $Y1 $Y2; do
    kill -CONT "$p" 2>/dev/null
    kill "$p" 2>/dev/null
  done
  for p in $BAR $ONCE; do kill "$p" 2>/dev/null; done
  wait 2>/dev/null
  rm -rf "$TMP"
}
trap cleanup EXIT

if ! swiftc -O "$HERE/bar-ax.swift" -o "$AX" 2>"$TMP/swiftc.log"; then
  cat "$TMP/swiftc.log"
  echo "RESULT: some checks FAILED (Accessibility helper did not build)"
  exit 1
fi

open_menu() { "$AX" open "$BAR"; }
close_menu() { "$AX" close "$BAR" >/dev/null 2>&1; }
is_open() { "$AX" is-open "$BAR"; }
menu_closed() { # up to 2 s
  for _ in $(seq 20); do
    is_open || return 0
    sleep 0.1
  done
  return 1
}
read_rows() { "$AX" rows "$BAR" >"$TMP/$1"; }
plain() { printf '%s' "$1" | LC_ALL=C sed $'s/\xe2\x80\x87/ /g; s/\xe2\x80\x89/ /g'; } # figure, thin space
title=""
title_matches() { # <pid> <regex>: up to 5 s for the status item title to match
  for _ in $(seq 50); do
    title=$("$AX" title "$1" 2>/dev/null)
    plain "$title" | grep -Eq "$2" && return 0
    sleep 0.1
  done
  return 1
}
choose_style() { # <label>: presses <label> in the 메뉴바 표시 submenu
  for _ in 1 2 3; do
    if open_menu && "$AX" style "$BAR" "$1" >/dev/null; then menu_closed; return 0; fi
    close_menu
    sleep 1
  done
  return 1
}
marked() { # <label>: the 메뉴바 표시 submenu checks <label> and nothing else
  open_menu && "$AX" styles "$BAR" >"$TMP/styles.txt"
  close_menu
  [ "$(grep -c '^✓' "$TMP/styles.txt")" = 1 ] && grep -q "^✓	$1\$" "$TMP/styles.txt"
}
in_section() { grep -q "^proc	$2	$3	" "$TMP/$1"; } # <rows-file> <section> <pid>
procs_of() { grep '^proc' "$TMP/$1" | cut -f2,3,5; }
titles_match_targets() { # every process row title starts with the name its submenu acts on
  local kind section pid title name
  while IFS=$'\t' read -r kind section pid title name; do
    [ "$kind" = proc ] || continue
    name=${name:0:17}
    [ -n "$name" ] && [ "${title:0:${#name}}" = "$name" ] || return 1
  done <"$TMP/$1"
}
state() { ps -o state= -p "$1" 2>/dev/null | cut -c1; }
wait_state() { # <pid> <T|R>: up to 3 s
  for _ in $(seq 30); do
    [ "$(state "$1")" = "$2" ] && return 0
    sleep 0.1
  done
  return 1
}
ended() { local s; s=$(state "$1"); [ -z "$s" ] || [ "$s" = Z ]; }
status=""
reap() { # <pid>: waits up to 3 s for the process to end, sets $status
  for _ in $(seq 30); do
    ended "$1" && break
    sleep 0.1
  done
  if ended "$1"; then
    wait "$1"
    status=$?
  else
    status=running
  fi
}

# press_in <section> <owned-pid> <title> [<confirm-title>]: opens the menu, presses the
# item if <owned-pid> has a row in <section>, retries when the menu closes first.
press_in() {
  local section=$1 pid=$2
  shift 2
  for _ in 1 2 3 4 5; do
    if open_menu && read_rows press.txt && in_section press.txt "$section" "$pid"; then
      if "$AX" press "$BAR" "$pid" "$section" "$@" >"$TMP/pressed.txt"; then
        echo "      pressed: $(cat "$TMP/pressed.txt")"
        return 0
      fi
    fi
    close_menu
    sleep 1
  done
  return 1
}

echo "== --style starts each style"
for run in "bars|$BARS_RE" "numbers|$NUMBERS_RE"; do
  style=${run%%|*}
  "$BIN" --style "$style" 2>/dev/null &
  ONCE=$!
  check "--style $style: status item of pid $ONCE shows its title" title_matches "$ONCE" "${run#*|}"
  echo "      title: '$title'"
  kill "$ONCE" 2>/dev/null
  wait "$ONCE" 2>/dev/null
  ONCE=""
done

"$BIN" --style text 2>"$TMP/bar.log" &
BAR=$!
echo "salpi-bar pid $BAR"

echo "== status item title"
check "--style text: status item of pid $BAR shows 'CPU n%  MEM n%'" title_matches "$BAR" "$TEXT_RE"
echo "      title: '$title'"
for _ in 1 2 3; do
  before=$(sysctl -n kern.memorystatus_vm_pressure_level)
  title=$("$AX" title "$BAR")
  after=$(sysctl -n kern.memorystatus_vm_pressure_level)
  [ "$before" = "$after" ] && break
done
if [ "$before" -ge 2 ]; then first="!"; else first="C"; fi
check "title starts with '$first' at memory pressure level $before" test "${title:0:1}" = "$first"
check "salpi-bar has no windows" test "$("$AX" windows "$BAR")" = 0

echo "== menu sections"
open_menu
read_rows open.txt
close_menu
check "menu closes on request" menu_closed
for word in "CPU: " "메모리: " "저장 용량: " "배터리" "네트워크: "; do
  check "summary heading starting with '$word'" grep -q "^summary	$word" "$TMP/open.txt"
done
check "CPU heading has a 10-cell gauge" grep -Eq '^summary	CPU: [0-9]+\.[0-9]%  [▇▁]{10}$' "$TMP/open.txt"
check "no summary row shows a zero percent or 0.0°C reading of an unread fact" \
  test "$(grep -Ec '^summary	(배터리|성능 최대치|온도): 0\.0' "$TMP/open.txt")" = 0

echo "== summary values against the system, read right after the menu"
row() { grep -m1 "^summary	$1" "$TMP/open.txt" | cut -f2-; } # <prefix>
after() { # <heading prefix>: the row right below the heading
  awk -F'\t' -v h="$1" 'found { print $2; exit } $1 == "summary" && index($2, h) == 1 { found = 1 }' "$TMP/open.txt"
}
num() { grep -Eo '[0-9]+(\.[0-9]+)?' | head -1; }
near() { awk -v a="$1" -v b="$2" -v d="$3" 'BEGIN { x = a - b; if (x < 0) x = -x; exit !(x <= d) }'; }
to_bytes() { # "494.4 GB" -> bytes, powers of 1000
  awk '{ u["B"] = 1; u["kB"] = 1e3; u["MB"] = 1e6; u["GB"] = 1e9; u["TB"] = 1e12; printf "%.0f", $1 * u[$2] }'
}
pmset_batt=$(pmset -g batt)
cycles_truth=$(ioreg -rn AppleSmartBattery 2>/dev/null | awk '/"CycleCount" = / { print $NF; exit }')
iface=$(route -n get default 2>/dev/null | awk '$1 == "interface:" { print $2 }')
ip_truth=$( [ -n "$iface" ] && ipconfig getifaddr "$iface" 2>/dev/null)
df_total=$(df -k / | awk 'NR == 2 { printf "%.0f", $2 * 1024 }')

if echo "$pmset_batt" | grep -q InternalBattery; then
  batt_truth=$(echo "$pmset_batt" | grep -Eo '[0-9]+%' | head -1 | tr -d %)
  batt_menu=$(row "배터리: " | num)
  check "battery $batt_menu% is within 1 of pmset $batt_truth%" near "${batt_menu:-x}" "$batt_truth" 1
  check "cycle count row equals ioreg CycleCount $cycles_truth" test "$(row "사이클 수: " | num)" = "$cycles_truth"
else
  check "no battery: single row 배터리: 설치되지 않음" test "$(row "배터리")" = "배터리: 설치되지 않음"
fi

if [ -n "$ip_truth" ]; then
  check "local IP row equals ipconfig getifaddr $iface" test "$(row "로컬 IP: ")" = "로컬 IP: $ip_truth"
else
  check "no default route: 네트워크: 연결 없음" test "$(row "네트워크: ")" = "네트워크: 연결 없음"
fi

storage_total=$(after "저장 용량: " | sed 's/^.*: //' | awk -F' / ' '{ print $2 }' | to_bytes)
check "storage total $(after "저장 용량: " | sed 's/^.*\/ //') is within 1% of df / ($df_total bytes)" \
  near "${storage_total:-0}" "$df_total" "$(awk -v t="$df_total" 'BEGIN { print t / 100 }')"

split_sum=$(for word in 시스템 사용자 대기; do row "$word: " | num; done | awk '{ s += $1; n++ } END { if (n == 3) print s }')
check "system + user + idle = ${split_sum:-missing}, within 0.5 of 100" near "${split_sum:-0}" 100 0.5
echo "      CPU rows: $(grep -E '^summary	(CPU|시스템|사용자|대기)' "$TMP/open.txt" | cut -f2 | paste -sd '|' -)"
check "section $CPU_TOP has 5 process rows" test "$(grep -c "^proc	$CPU_TOP	" "$TMP/open.txt")" = 5
check "section 메모리 상위 has 5 process rows" test "$(grep -c '^proc	메모리 상위	' "$TMP/open.txt")" = 5
check "no $STOPPED section while nothing of ours is stopped" \
  test "$(grep -c "^section	$STOPPED" "$TMP/open.txt")" = 0
check "last item is 종료" test "$(tail -1 "$TMP/open.txt")" = "item	종료"
if [ -x "$(dirname "$BIN")/salpi" ]; then
  check "detail item shown when salpi sits next to salpi-bar" grep -q "^item	터미널에서 자세히 보기" "$TMP/open.txt"
else
  check "detail item hidden without salpi next to salpi-bar" \
    test "$(grep -c "터미널에서 자세히 보기" "$TMP/open.txt")" = 0
fi

echo "== suspend, resume and terminate a burner through the menu"
yes >/dev/null &
Y1=$!
echo "      burner 1 pid $Y1"
shown=1
for _ in $(seq 10); do
  open_menu && read_rows top.txt
  close_menu
  if in_section top.txt "$CPU_TOP" "$Y1"; then shown=0; break; fi
  sleep 1
done
check "burner 1 appears in $CPU_TOP" test $shown = 0

press_in "$CPU_TOP" "$Y1" "일시 정지 · yes ($Y1)"
check "suspend from $CPU_TOP stops burner 1 (state T)" wait_state "$Y1" T
check "menu closed after the press" menu_closed
close_menu

press_in "$STOPPED" "$Y1" "재개 · yes ($Y1)"
check "$STOPPED listed burner 1 and resume ran it again (state R)" wait_state "$Y1" R
check "that menu showed the suspend result" grep -q "^summary	최근 동작: yes($Y1) 일시 정지 완료" "$TMP/press.txt"
close_menu

press_in "$CPU_TOP" "$Y1" "종료 요청 · yes ($Y1)"
sleep 0.5
check "pressing 종료 요청 alone sends nothing (burner 1 still running)" test "$(state "$Y1")" = R
close_menu
press_in "$CPU_TOP" "$Y1" "종료 요청 · yes ($Y1)" "yes ($Y1) 종료 요청 확인"
reap "$Y1"
check "confirming 종료 요청 ends burner 1 with status 143 (got $status)" test "$status" = 143
Y1=""
close_menu

echo "== rows stay frozen while the menu is open"
frozen_checked=1
for attempt in 1 2 3 4 5 6; do
  open_menu || continue
  read_rows frozen-1.txt
  yes >/dev/null &
  Y2=$!
  changed=1
  for _ in $(seq 16); do
    read_rows frozen-2.txt
    if ! cmp -s "$TMP/frozen-1.txt" "$TMP/frozen-2.txt"; then changed=0; break; fi
    sleep 0.1
  done
  still_open=1
  is_open && still_open=0
  close_menu
  if [ $changed = 0 ] && [ $still_open = 0 ]; then
    echo "      attempt $attempt: values updated while the menu stayed open"
    frozen_checked=0
    break
  fi
  echo "      attempt $attempt: menu closed before a 1 s tick, retrying"
  kill "$Y2" 2>/dev/null
  wait "$Y2" 2>/dev/null
  Y2=""
  sleep 1
done
check "a tick updated row values while the menu was open" test $frozen_checked = 0
check "process rows kept members and order after burner 2 started" \
  diff <(procs_of frozen-1.txt) <(procs_of frozen-2.txt)
check "each row title names the process its submenu acts on" titles_match_targets frozen-2.txt
check "burner 2 did not join the open menu" test "$(grep -c "	${Y2:-none}	" "$TMP/frozen-2.txt")" = 0

echo "== force kill a second burner through the menu"
sleep 1
press_in "$CPU_TOP" "$Y2" "강제 종료 · yes ($Y2)" "yes ($Y2) 강제 종료 확인"
reap "$Y2"
check "reopened menu listed burner 2, confirming 강제 종료 ends it with status 137 (got $status)" \
  test "$status" = 137
Y2=""
close_menu

echo "== title styles from the 메뉴바 표시 submenu"
check "submenu checks 글자, the --style of this run" marked 글자
for run in "막대|$BARS_RE" "숫자|$NUMBERS_RE" "글자|$TEXT_RE"; do
  label=${run%%|*}
  choose_style "$label"
  check "pressing $label changes the status item title to its style" title_matches "$BAR" "${run#*|}"
  echo "      title: '$title'"
  check "submenu checks $label after the press" marked "$label"
done

echo "== quit"
check "menu is closed" menu_closed
check "salpi-bar is still running" kill -0 "$BAR"
status=running
for _ in 1 2 3; do
  if open_menu && "$AX" quit "$BAR"; then
    reap "$BAR"
    break
  fi
  close_menu
  sleep 1
done
check "종료 item quits salpi-bar with status 0 (got $status)" test "$status" = 0
[ "$status" = 0 ] && BAR=""

echo
if [ $failed = 0 ]; then
  echo "$checks checks, all passed"
  echo "RESULT: all checks passed"
else
  echo "$checks checks, $failed failed"
  echo "RESULT: some checks FAILED"
  exit 1
fi
