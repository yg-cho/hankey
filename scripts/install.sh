#!/bin/bash
# 릴리스 빌드를 설치하고 로그인 시 자동 실행으로 등록. 다시 실행하면 새 빌드로 교체.
# 사용: scripts/install.sh   (서명 인증서 지정: JARI_SIGN_IDENTITY=<해시>)
set -euo pipefail

REPO=$(cd "$(dirname "$0")/.." && pwd)
SRC=$REPO/target/release/jari
DEST=$HOME/.local/bin/jari
LABEL=local.jari
PLIST=$HOME/Library/LaunchAgents/$LABEL.plist
LOG=$HOME/Library/Logs/jari.log
DOMAIN=gui/$(id -u)

[ -x "$SRC" ] || { echo "릴리스 빌드 없음: cargo build --release 먼저 실행" >&2; exit 1; }
IDENTITY=${JARI_SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk '/^ *1\)/ { print $2 }')}
[ -n "$IDENTITY" ] || { echo "코드 서명 인증서 없음" >&2; exit 1; }

if launchctl print "$DOMAIN/$LABEL" >/dev/null 2>&1; then
  launchctl bootout "$DOMAIN/$LABEL"
  for _ in $(seq 1 50); do
    launchctl print "$DOMAIN/$LABEL" >/dev/null 2>&1 || break
    sleep 0.1
  done
fi

mkdir -p "$(dirname "$DEST")" "$(dirname "$PLIST")" "$(dirname "$LOG")"
# macOS caches a signature per file; rewriting an executed binary in place gets the next launch killed.
cp "$SRC" "$DEST.new"
codesign --force --sign "$IDENTITY" --identifier "$LABEL" "$DEST.new"
mv -f "$DEST.new" "$DEST"

cat >"$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array><string>$DEST</string><string>run</string></array>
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
echo "설치 완료: $DEST, 로그 $LOG"
