# WheelFlip

휠 마우스의 세로 스크롤만 반전하는 macOS 메뉴바 앱. 트랙패드(내장 · Magic Trackpad)는 건드리지 않는다.

## 동작

- 스크롤 이벤트를 가로채 줄 단위(비연속) 이벤트만 세로 값의 부호를 뒤집는다. 휠 마우스는 줄 단위, 트랙패드는 픽셀 단위(연속) 이벤트를 낸다.
- 가로 스크롤과 시스템 설정은 바꾸지 않는다. 앱을 끄면 원래대로 돌아간다.
- Magic Mouse 는 연속 이벤트를 내므로 반전되지 않는다.

## 빌드 · 설치

```bash
scripts/build-app.sh            # dist/WheelFlip.app
scripts/build-app.sh --install  # /Applications/WheelFlip.app 로 복사
swift test
```

처음 실행하면 손쉬운 사용 권한을 묻는다. 시스템 설정 → 개인정보 보호 및 보안 → 손쉬운 사용에서 WheelFlip 을 켜면 재실행 없이 바로 동작한다.

ad-hoc 서명이라 다시 빌드하면 권한을 다시 허용해야 한다. `WHEELFLIP_SIGN_ID=<인증서 해시>` 를 주고 빌드하면 권한이 유지된다.

## 주의

- Scroll Reverser 같은 다른 반전 앱과 함께 켜면 두 번 반전되어 상쇄된다. 하나만 켠다.
- 메뉴의 "이번 실행: 마우스 반전 N · 트랙패드 통과 M" 으로 어느 장치가 어떻게 판별됐는지 확인할 수 있다.

스펙: `../.specify/specs/wheelflip-menubar-app/spec.md`
