#!/bin/bash
# 설치 도구 자동 검사(스펙 7장). 시험 모드 · 임시 서명으로만 실행, 실제 설치 위치 · launchd · 앱은 건드리지 않음.
set -uo pipefail

REPO=$(cd "$(dirname "$0")" && pwd -P)
TOOL=$REPO/macutils
TABLE=$REPO/tools.conf
NAME=$(sed -n "s/^NAME=//p" "$TOOL")

for v in $(compgen -e | grep -E '_SIGN_ID(ENTITY)?$'); do unset "$v"; done
ROOT=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/check.XXXXXX")" && pwd -P)
STATUS=$ROOT/status.txt
LOG=$ROOT/check.log
: "${ROOT:?}"

mu() { "$TOOL" --test-root "$ROOT" "$@" >>"$LOG" 2>&1; }

PASS=0
FAIL=0
check() {
  local desc=$1
  shift
  if "$@" >/dev/null 2>&1; then
    PASS=$((PASS + 1))
    echo "  ok    $desc"
  else
    FAIL=$((FAIL + 1))
    echo "  FAIL  $desc"
  fi
}
same() { [ "$1" = "$2" ]; }
fails() { ! "$@"; }

tools() { awk '/^\[.+\]$/ { print substr($0, 2, length($0) - 2) }' "$TABLE"; }

# Values of one table key for one tool, read independently of the tool's own parser.
table() {
  awk -v tool="$1" -v key="$2" '
    /^\[.+\]$/ { cur = substr($0, 2, length($0) - 2); next }
    cur == tool && $1 == key { v = $0; sub(/^[^=]*=[ ]*/, "", v); print v }' "$TABLE"
}

installed() {
  local dir=$ROOT/bin
  [ "$(table "$1" kind)" = app ] && dir=$ROOT/Applications
  table "$1" file | while read -r path _; do echo "$dir/${path##*/}"; done
}

label() { table "$1" autostart | awk '$1 == "agent" { print $2 }'; }

all_present() { local p; while read -r p; do [ -e "$p" ] || return 1; done < <(installed "$1"); }
all_absent() { local p; while read -r p; do [ ! -e "$p" ] || return 1; done < <(installed "$1"); }
all_built() { local path; while read -r path _; do [ -e "$REPO/apps/$1/$path" ] || return 1; done < <(table "$1" file); }
hashes() { installed "$1" | while read -r p; do find "$p" -type f -exec shasum {} +; done | sort; }

status_of() {
  awk -v tool="$1" -v key="$2" '
    /^[^ ]/ { cur = $1; next }
    cur == tool { line = $0; sub(/^  /, "", line)
      if (index(line, key) == 1) { v = substr(line, length(key) + 1); sub(/^ +/, "", v); print v } }' "$STATUS"
}
refresh_status() { "$TOOL" --test-root "$ROOT" status >"$STATUS" 2>>"$LOG"; }

commit_of() { git -C "$REPO" log -1 --format=%h -- "apps/$1"; }

expected_signature() {
  local tool=$1 out= n=0 path ident
  while read -r path ident; do
    n=$((n + 1))
    out="$out; ${path##*/}: 임시 서명, 식별자 $ident"
  done < <(table "$tool" file)
  out=${out#; }
  [ "$n" = 1 ] && out=${out#*: }
  echo "$out"
}

signed_adhoc_as_table() {
  local tool=$1 path ident dest info
  dest=$(dirname "$(installed "$tool" | head -n 1)")
  while read -r path ident; do
    info=$(codesign -dv "$dest/${path##*/}" 2>&1) || return 1
    echo "$info" | grep -qx "Identifier=$ident" || return 1
    echo "$info" | grep -qx "Signature=adhoc" || return 1
  done < <(table "$tool" file)
}

agent_ok() {
  local tool=$1 lbl plist run
  lbl=$(label "$tool")
  [ -n "$lbl" ] || return 0
  plist=$ROOT/LaunchAgents/$lbl.plist
  plutil -lint "$plist" || return 1
  run=$(table "$tool" run)
  same "$(plutil -extract ProgramArguments.0 raw -o - "$plist")" "$ROOT/bin/${run%% *}"
}

start_call_recorded() {
  local tool=$1 lbl
  lbl=$(label "$tool")
  if [ -n "$lbl" ]; then
    grep -qx "launchctl bootstrap gui/$(id -u) $ROOT/LaunchAgents/$lbl.plist" "$ROOT/calls.log"
  else
    grep -qx "open $(installed "$tool")" "$ROOT/calls.log"
  fi
}

only_known_calls() { ! grep -vE '^(launchctl (bootstrap|bootout) |osascript -e |pkill -x |open )' "$ROOT/calls.log"; }

seed_data() {
  local p
  while IFS= read -r p; do
    mkdir -p "$(dirname "$ROOT/home/$p")"
    echo seed >"$ROOT/home/$p"
  done < <(table "$1" data)
}
data_present() { local p; while IFS= read -r p; do [ -e "$ROOT/home/$p" ] || return 1; done < <(table "$1" data); }
data_absent() { local p; while IFS= read -r p; do [ ! -e "$ROOT/home/$p" ] || return 1; done < <(table "$1" data); }

snapshot() { (cd "$ROOT" && find bin Applications LaunchAgents home -type f -exec shasum {} + 2>/dev/null | sort); }

# Real install locations and running processes, read only, to prove the run left them alone.
real_state() {
  local tool path lbl name
  for tool in $(tools); do
    table "$tool" file | while read -r path _; do
      name=${path##*/}
      for p in "$HOME/.local/bin/$name" "/Applications/$name"; do
        stat -f '%N %m %i' "$p" 2>/dev/null || echo "$p absent"
      done
      pgrep -x "${name%.app}" | tr '\n' ' '
      echo
    done
    lbl=$(label "$tool")
    [ -z "$lbl" ] || stat -f '%N %m %i' "$HOME/Library/LaunchAgents/$lbl.plist" 2>/dev/null || true
  done
  ls -d "$HOME/Library/Application Support/$NAME" 2>/dev/null || true
}

status_all() {
  local want=$1 tool
  for tool in $(tools); do
    case $want in
      none) same "$(status_of "$tool" 설치)" 없음 || return 1 ;;
      installed) status_installed "$tool" || return 1 ;;
    esac
  done
}

status_installed() {
  local tool=$1
  case $(status_of "$tool" 설치) in 설치됨*) ;; *) return 1 ;; esac
  same "$(status_of "$tool" 버전)" "$(commit_of "$tool")" &&
    same "$(status_of "$tool" 서명)" "$(expected_signature "$tool")"
}

REAL_BEFORE=$(real_state)
NAMES=$(tools)
echo "검사 폴더: $ROOT"

echo "== 시험 스위치 거부"
check "상대 경로" fails "$TOOL" --test-root relative help
check "없는 폴더" fails "$TOOL" --test-root "$ROOT/none" help
check "값 없음" fails "$TOOL" --test-root
check "= 붙인 형태" fails "$TOOL" --test-root="$ROOT" help
check "명령 뒤에 둔 경우" fails "$TOOL" help --test-root "$ROOT"
check "루트 폴더" fails "$TOOL" --test-root / help
check "홈 폴더" fails "$TOOL" --test-root "$HOME" help

echo "== 처음 상태"
refresh_status
check "status: 4종 모두 없음" status_all none

echo "== 전체 설치 (목록에서 a 선택)"
check "install 성공" mu install <<<"a"
for tool in $NAMES; do
  check "$tool: apps/$tool 안에서 빌드됨" all_built "$tool"
done
for tool in $NAMES; do
  check "$tool: 표의 산출물이 모두 제자리" all_present "$tool"
  check "$tool: 임시 서명 · 표의 서명 식별자" signed_adhoc_as_table "$tool"
  check "$tool: LaunchAgent plist 가 설치된 실행 파일을 가리킴" agent_ok "$tool"
  check "$tool: 시작 호출은 기록만 됨" start_call_recorded "$tool"
done
check "기록된 호출은 launchctl · osascript · pkill · open 뿐" only_known_calls
refresh_status
check "status: 4종 모두 설치됨 · 버전 · 서명" status_all installed

echo "== 같은 설치 2회"
S1=$(snapshot)
check "install 재실행 성공" mu install $NAMES
check "설치 결과 동일" same "$S1" "$(snapshot)"
refresh_status
check "status: 그대로 설치됨" status_all installed

echo "== 전체 제거 (설정 · 로그 보존)"
for tool in $NAMES; do seed_data "$tool"; done
check "remove 성공" mu remove $NAMES
for tool in $NAMES; do
  check "$tool: 설치 파일 삭제" all_absent "$tool"
  check "$tool: 설정 · 로그 보존" data_present "$tool"
done
check "LaunchAgent plist 삭제" fails ls "$ROOT/LaunchAgents/"*.plist
refresh_status
check "status: 4종 모두 없음" status_all none

echo "== 1종만 설치 (목록에서 번호 선택)"
FIRST=$(echo "$NAMES" | sed -n 1p)
check "install 성공" mu install <<<"1"
check "$FIRST: 설치됨" all_present "$FIRST"
for tool in $NAMES; do
  [ "$tool" = "$FIRST" ] || check "$tool: 설치 안 됨" all_absent "$tool"
done
refresh_status
check "status: $FIRST 만 설치됨" status_installed "$FIRST"
check "status: 나머지 없음" same "$(for t in $NAMES; do [ "$t" = "$FIRST" ] || status_of "$t" 설치; done | sort -u)" 없음

echo "== 추가 설치"
ADD=$(for t in $NAMES; do [ "$(table "$t" kind)" != "$(table "$FIRST" kind)" ] && { echo "$t"; break; }; done)
BEFORE=$(hashes "$FIRST")
check "install $ADD 성공" mu install "$ADD"
check "$ADD: 설치됨" all_present "$ADD"
check "$FIRST: 그대로" same "$BEFORE" "$(hashes "$FIRST")"
refresh_status
check "status: $FIRST · $ADD 설치됨" status_installed "$FIRST"
check "status: $ADD 설치됨" status_installed "$ADD"

echo "== 제거 (설정 · 로그 보존)"
check "remove $FIRST 성공" mu remove "$FIRST"
check "$FIRST: 설치 파일 삭제" all_absent "$FIRST"
check "$FIRST: 설정 · 로그 보존" data_present "$FIRST"
check "$ADD: 영향 없음" all_present "$ADD"
refresh_status
check "status: $FIRST 없음" same "$(status_of "$FIRST" 설치)" 없음
check "status: $ADD 설치됨" status_installed "$ADD"

echo "== --purge 제거"
seed_data "$ADD"
check "remove $ADD --purge 성공" mu remove "$ADD" --purge
check "$ADD: 설치 파일 삭제" all_absent "$ADD"
check "$ADD: 설정 · 로그 삭제" data_absent "$ADD"
check "$FIRST: 설정 · 로그는 그대로" data_present "$FIRST"
check "같은 제거 재실행 성공" mu remove "$ADD" --purge
refresh_status
check "status: 4종 모두 없음" status_all none

echo "== 잘못된 입력"
S1=$(snapshot)
check "표에 없는 도구 거부" fails mu install nosuchtool
check "없는 번호 거부" fails mu install <<<"9"
check "remove 에 도구 없음 거부" fails mu remove --purge
check "설치 결과 변화 없음" same "$S1" "$(snapshot)"

echo "== 실제 시스템"
check "실제 설치 위치 · 실행 중인 프로세스 변화 없음" same "$REAL_BEFORE" "$(real_state)"

echo
if [ "$FAIL" = 0 ]; then
  echo "RESULT: PASS ($PASS checks)"
  rm -rf "$ROOT"
else
  echo "RESULT: FAIL ($FAIL of $((PASS + FAIL)) checks failed, log: $LOG)"
  exit 1
fi
