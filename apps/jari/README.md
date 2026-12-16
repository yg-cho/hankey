# jari

단축키 창 배치 도구. 실행 파일 1개, 메뉴바에 글자 항목(`◧`) 1개.

- Spectacle 1.2 와 같은 단축키 · 같은 창 배치
  * 계산 규칙: Spectacle 의 창 위치 계산 JS 20개와 같은 결과(일치 검사 66,000건)
  * 절반 · 모서리: 같은 키 반복 시 1/2 → 2/3 → 1/3 순환
- 대상: 맨 앞 앱의 포커스 창, 손쉬운 사용 API 로 위치 · 크기 변경
- 사용 가능 영역: `NSScreen.visibleFrame` (디스플레이별 메뉴바 · Dock 제외)
- 단축키 수신: Carbon `RegisterEventHotKey`, 등록한 조합만 전달받음
- 메뉴바 항목 메모리 실측(릴리스 빌드, macOS 27.0 arm64, 디스플레이 1대, 2026-12-15, `verify-real.sh` 실행 1회 · 상태마다 5회 측정)
  * 물리 메모리(phys_footprint), 메뉴를 연 적 없는 대기 상태: 11.8 MB(12,032 ~ 12,128 KB, 예산 14 MB)
  * 메뉴를 열고 닫은 뒤: 18.4 ~ 18.6 MB(18,832 ~ 19,040 KB, 예산 20 MB)
  * `--faceless`: 6.7 ~ 6.8 MB(6,848 ~ 6,992 KB, 예산 10 MB)
  * 증가분 추정: 메뉴바 항목 약 5 MB, 메뉴 첫 표시 약 7 MB(메뉴 창 · 글자 그리기, 항목 분해 측정 없음)
  * CPU, 메뉴바 항목 있는 대기 상태 30초: jari 0.10 ms, 같은 구간 아무 일도 안 하는 AppKit 앱 0.15 ms
- 메뉴바 항목 추가 전 실측(디스플레이 2대, 지금의 `--faceless` 와 같은 형태)
  * 물리 메모리(phys_footprint), 대기 상태: 7.1 ~ 7.3 MB, 실행 3회 · 실행마다 5회 측정(7,105 ~ 7,281 KB)
  * 단축키 6회 처리 후 대기 상태: 7.2 ~ 7.4 MB(7,153 ~ 7,393 KB)
  * CPU, 시작 후 30초 지나 안정된 대기 상태: CPU 시간 증가 0 µs(15초 간격 측정, 최장 4분 연속 0)
  * CPU, 검사 스크립트의 마지막 단축키 약 12초 뒤 30초: jari 0.1 ms, 같은 구간 아무 일도 안 하는 AppKit 앱 0.15 ms
  * 다른 프로세스의 단축키 · 창 이동 · 앱 전환으로는 깨어나지 않음(실측)
  * 예외: 가끔 외부 이벤트로 15초당 0.5 ~ 3.5 ms, 아무 일도 안 하는 AppKit 앱도 같은 시각에 비슷한 양(원인 미확인)
  * 비교: AppKit 을 불러오지 않는 시험 빌드 4.7 ~ 4.9 MB, AppKit · `NSApplication` 비용 약 2.4 MB
  * 실행 파일 421 KB, 메뉴바 항목 추가 후 463 KB

## 빌드 · 실행

```sh
cargo build --release
./target/release/jari check
./target/release/jari run
```

| 명령 | 동작 |
|---|---|
| `jari run [--pid <PID>] [--config <경로>] [--faceless]` | 단축키 대기, 메뉴바 항목 표시. 시작 시 권한 상태 한 줄, 처리한 단축키 · 메뉴 줄마다 한 줄 출력 |
| `jari do <동작>... [--pid <PID>]` | 동작을 차례로 실행 후 종료. 되돌리기 기록은 한 번 실행 안에서만 유지 |
| `jari frame [--pid <PID>]` | 대상 창 위치 · 크기 출력 |
| `jari screens` | 디스플레이별 전체 · 사용 가능 영역 출력. 0번이 주 디스플레이 |
| `jari check` | 손쉬운 사용 권한 상태 출력 |

- 좌표: Cocoa 기준(주 디스플레이 왼쪽 아래 원점, 위쪽이 +), `x y 폭 높이`
- `--pid`: 맨 앞 창 대신 그 프로세스의 창을 대상으로 함(검증용)
- `--config`: 기본 설정 파일 대신 그 파일의 단축키 사용, 가져오기 · 파일 생성 없음
- `--faceless`: 메뉴바 항목 없이 실행(이전 형태, 메모리 비교용)
- 종료 코드: 0 성공, 1 실행 실패(권한 없음 · 대상 창 없음 · 되돌릴 이동 없음 등), 2 잘못된 인자

## 동작

| 동작 | `shortcut_name` | 기본 단축키 | 배치 |
|---|---|---|---|
| `left-half` · `right-half` | `MoveToLeftHalf` · `MoveToRightHalf` | `alt+cmd+left` · `alt+cmd+right` | 좌 · 우 절반, 반복 시 폭 순환 |
| `top-half` · `bottom-half` | `MoveToTopHalf` · `MoveToBottomHalf` | `alt+cmd+up` · `alt+cmd+down` | 상 · 하 절반, 반복 시 높이 순환 |
| `upper-left` · `upper-right` | `MoveToUpperLeft` · `MoveToUpperRight` | `ctrl+cmd+left` · `ctrl+cmd+right` | 위쪽 1/4, 반복 시 폭 순환 |
| `lower-left` · `lower-right` | `MoveToLowerLeft` · `MoveToLowerRight` | `ctrl+shift+cmd+left` · `ctrl+shift+cmd+right` | 아래쪽 1/4, 반복 시 폭 순환 |
| `next-third` · `previous-third` | `MoveToNextThird` · `MoveToPreviousThird` | `ctrl+alt+right` · `ctrl+alt+left` | 세로 3칸 → 가로 3칸 순환 |
| `fullscreen` | `MoveToFullscreen` | `alt+cmd+f` | 사용 가능 영역 전체 |
| `center` | `MoveToCenter` | `alt+cmd+c` | 크기 유지, 가운데 |
| `next-display` · `previous-display` | `MoveToNextDisplay` · `MoveToPreviousDisplay` | `ctrl+alt+cmd+right` · `ctrl+alt+cmd+left` | 옆 디스플레이, 들어가면 가운데 · 안 들어가면 영역 전체 |
| `larger` · `smaller` | `MakeLarger` · `MakeSmaller` | `ctrl+alt+shift+right` · `ctrl+alt+shift+left` | 변마다 30 pt 증감, 닿은 가장자리 유지, 영역 1/4 이하로는 안 줄어듦 |
| `undo` · `redo` | `UndoLastMove` · `RedoLastMove` | `alt+cmd+z` · `alt+shift+cmd+z` | 창별 이동 되돌리기 · 다시 실행(창마다 50회, 창 32개까지) |

- 창이 요청 크기를 못 받으면(최소 크기 등) 크기는 그대로 두고 사용 가능 영역 안으로 위치만 이동
- macOS 전체 화면 모드 창은 옮기지 않음

## 메뉴바 항목

- `jari run`: 메뉴바에 글자 `◧` 1개 표시
  * 그림 · 창 · 설정 화면 없음, Dock · 앱 전환기에 안 보임(활성화 정책 `Accessory`)
  * `--faceless`: 메뉴바 항목 없음(활성화 정책 `Prohibited`, 이전 형태)
- 메뉴 구성(위에서 아래)
  * 동작 18개: Spectacle 메뉴와 같은 묶음 순서, 묶음 사이 구분선
  * 손쉬운 사용 권한 상태 1줄, 권한 없으면 `권한 요청…` 줄 추가(macOS 허용 요청 창)
  * `설정 파일 열기`: 설정 파일을 기본 텍스트 편집기로 열기, 파일 없이 기본값으로 실행 중이면 비활성
  * `종료`
- 동작 줄
  * 설정된 단축키를 메뉴 오른쪽 자리에 표시, 단축키 없는 동작도 줄 표시
  * 누르면 단축키와 같은 경로로 실행 · 같은 형식의 출력 한 줄
  * 대상: 단축키와 같음(맨 앞 앱의 포커스 창, `--pid` 지정 시 그 프로세스)
  * 되돌리기 기록: 단축키 · 메뉴 공용
- 메뉴의 단축키 표시는 표시 전용
  * 메뉴 위임(`menuHasKeyEquivalent`)이 키 대응 검색을 거절, 메뉴가 키를 받아 실행하는 경로 없음
  * 키 처리는 Carbon 등록만 담당(실기 검사: 누를 때마다 출력 정확히 1줄)
- 권한 상태: 메뉴를 열 때마다 다시 확인, 주기 확인 없음

## 설정 파일

- 위치: `~/Library/Application Support/jari/Shortcuts.json`, Spectacle 과 같은 형식
  * 없으면 `~/Library/Application Support/Spectacle/Shortcuts.json` 을 읽어 같은 내용으로 생성, Spectacle 파일은 읽기만
  * 둘 다 없으면 위 표의 기본 단축키 사용, 파일 생성 없음
  * 단축키 변경: 파일 편집 후 재시작
- 키 표기: `ctrl` · `alt` · `shift` · `cmd` 와 키 1개를 `+` 로 연결, 순서 · 대소문자 무관
  * 키: 글자 · 숫자 · 기호, `f1` ~ `f20`, `left` · `right` · `up` · `down`, `return` · `tab` · `space` · `delete` · `escape`, `home` · `end` · `pageup` · `pagedown` · `forwarddelete` · `help`, `keypad0` ~ `keypad9` 등 Spectacle 의 키 이름
  * 글자 · 기호 키: 미국 자판(ANSI) 위치 기준
- 빈 단축키(`""` · `null` · 항목 없음): 그 동작 미등록
- 오류로 시작 거부: 모르는 동작 이름, 모르는 키, 같은 동작 2번, 같은 키를 동작 2개에 지정

## 권한

- 손쉬운 사용: 시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 jari(또는 jari 를 실행한 터미널) 허용
- `run`: 권한 없어도 종료하지 않고 단축키 등록 후 대기
  * 시작 시 권한 상태 한 줄을 stderr 에 출력(로그 파일에서 확인)
  * 권한 없이 시작하면 macOS 의 손쉬운 사용 허용 요청 창 1회 표시, 안내 문구 출력
  * 권한 없는 동안 단축키: 창 조작 없이 실패 사유 한 줄 출력
  * 권한 확인 시점: 단축키를 누를 때마다, 주기 확인 없음(대기 중 CPU 사용 0 유지)
  * 허용 후: 재시작 없이 동작(2026-12-15 설치 시 확인, 같은 프로세스에서 허용 직후 단축키 5회 이동)
- `do` · `frame` · `check`: 권한 없으면 안내 문구 출력 후 종료 코드 1, 창 조작 시도 · 허용 요청 창 없음

## Spectacle 과 다른 점

- 설정 창 · 자동 업데이트 · 앱별 사용 안 함 목록 없음, 메뉴바 항목은 그림 대신 글자
- 실패 시 경고음 없음, `run` 출력에 실패 사유 한 줄
- 되돌리기 기록 단위: 창별
- 같은 조합을 다른 프로세스가 이미 등록해도 등록 성공, 누르면 두 프로세스 모두 반응(실측)
  * Spectacle 실행 중에 같은 단축키로 `jari run` 실행 시 창이 두 번 움직임, 전환 전 Spectacle 종료 필요

## 검증

```sh
cargo test
scripts/verify-real.sh target/release/jari
```

- `cargo test`: 단위 테스트 56개, 일치 검사 2개
  * 메뉴 구성: 동작 표와 불러온 단축키만으로 정해지는 순수 함수(줄 18개 · 묶음 순서 · 이름 · 줄별 단축키 · 단축키 없는 동작 줄)
  * 일치 검사: 시스템 `jsc` 로 Spectacle 의 JS 를 실행한 결과와 `geometry` 결과 비교
  * 입력: 연결된 디스플레이의 실제 사용 가능 영역 + 홀수 · 소수 · 음수 좌표 고정 영역 3개, 무작위 창과 반복 적용, 배치 동작마다 3,000건 · 디스플레이 이동 12,000건
  * JS 안의 CoreGraphics 함수 대역: 실제 CoreGraphics 와 2,000건 비교
  * Spectacle 또는 `jsc` 없으면 건너뜀
- `scripts/verify-real.sh`: 스크립트가 직접 띄운 시험용 창(`scripts/testwin.swift`)만 `--pid` 로 조작
  * 동작 18개, 반복 순환, 디스플레이 이동 양방향, 되돌리기 · 다시 실행 결과를 손쉬운 사용 API 로 다시 읽어 기대값과 비교
  * 단축키 경로: 임시 조합 `ctrl+alt+shift+cmd+F13` ~ `F17` 만 임시 파일로 등록, 키 이벤트 합성 후 창 위치와 `run` 출력 확인(누를 때마다 출력 정확히 1줄)
  * 메뉴바 항목: 스크립트가 띄운 `run` 의 항목만 pid 로 찾아 손쉬운 사용 API 로 읽기 · 누르기(`scripts/bar-ax.swift`, 설치본 `~/.local/bin/jari` 거부)
  * 메뉴 검사: 항목 글자 `◧`, 동작 줄 18개 · 묶음 · 임시 파일의 단축키 표시, 줄 2개(단축키 있는 줄 · 없는 줄)를 눌러 창 위치와 출력 확인
  * `--faceless`: 메뉴바 항목 없음, 단축키 동작 확인
  * 물리 메모리 상태별 5회 측정: 메뉴 연 적 없음 14 MB 이하, 메뉴 열고 닫은 뒤 20 MB 이하, `--faceless` 10 MB 이하면 통과
  * CPU 시간 30초 증가량 측정(µs 단위, `testwin cpu`, 메뉴바 항목 있는 `run`)
  * 같은 30초 동안 아무 일도 안 하는 AppKit 앱(`testwin idle`)보다 1 ms 넘게 더 쓰지 않으면 통과
  * 필요: `swiftc`, macOS 기본 `footprint`, 디스플레이 2대
  * 디스플레이 1대: 디스플레이 이동 검사 6건 건너뜀, 결과 줄에 건너뛴 수 표시 · 종료 코드 2

## 설치 · 전환

- 설치: `cargo build --release` 후 `scripts/install.sh`
  * 실행 파일: `~/.local/bin/jari`, 키체인의 코드 서명 인증서로 서명(식별자 `local.jari`)
  * 로그인 시 자동 실행: `~/Library/LaunchAgents/local.jari.plist`, 비정상 종료 시에만 재시작
  * 로그: `~/Library/Logs/jari.log` (시작 상태, 단축키마다 한 줄)
  * 다시 실행하면 새 빌드로 교체. 서명 식별자와 인증서가 같으면 손쉬운 사용 권한 유지(추정, 재설치 후 미확인)
- 첫 실행: macOS 권한 요청 창에서 시스템 설정을 열어 손쉬운 사용 목록의 `jari` 허용
- 전환: Spectacle 종료, 로그인 항목에서 Spectacle 제거(같이 실행하면 창이 두 번 이동)
- 중지: `launchctl bootout gui/$(id -u)/local.jari`
- 제거: 중지 후 `~/Library/LaunchAgents/local.jari.plist` · `~/.local/bin/jari` 삭제, 시스템 설정의 손쉬운 사용 목록에서 `jari` 제거
