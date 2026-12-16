#!/bin/bash
# 릴리스 빌드의 salpi · salpi-bar 를 설치하고 salpi-bar 를 로그인 시 자동 실행으로 등록. 다시 실행하면 새 빌드로 교체.
# 사용: scripts/install-bar.sh
set -euo pipefail

REPO=$(cd "$(dirname "$0")/.." && pwd)
BIN=$HOME/.local/bin
LABEL=local.salpi-bar
PLIST=$HOME/Library/LaunchAgents/$LABEL.plist
LOG=$HOME/Library/Logs/salpi-bar.log
DOMAIN=gui/$(id -u)

for name in salpi salpi-bar; do
  [ -x "$REPO/target/release/$name" ] || { echo "릴리스 빌드 없음($name): cargo build --release 먼저 실행" >&2; exit 1; }
done

if launchctl print "$DOMAIN/$LABEL" >/dev/null 2>&1; then
  launchctl bootout "$DOMAIN/$LABEL"
  for _ in $(seq 1 50); do
    launchctl print "$DOMAIN/$LABEL" >/dev/null 2>&1 || break
    sleep 0.1
  done
fi

mkdir -p "$BIN" "$(dirname "$PLIST")" "$(dirname "$LOG")"
for name in salpi salpi-bar; do
  # macOS caches a signature per file; rewriting an executed binary in place gets the next launch killed.
  cp "$REPO/target/release/$name" "$BIN/$name.new"
  mv -f "$BIN/$name.new" "$BIN/$name"
done

cat >"$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array><string>$BIN/salpi-bar</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>Crashed</key><true/></dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
  <key>StandardOutPath</key><string>$LOG</string>
  <key>StandardErrorPath</key><string>$LOG</string>
</dict>
</plist>
EOF
plutil -lint "$PLIST" >/dev/null

launchctl bootstrap "$DOMAIN" "$PLIST"
echo "설치 완료: $BIN/salpi-bar, 로그 $LOG"
