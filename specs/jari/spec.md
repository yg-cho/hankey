# Spec: jari — 단축키 창 배치 도구 (Spectacle 대체)

- 작성일: 2026-12-15
- 대상: 새 프로젝트 `jari/` (Rust 1.100, 개발 환경 macOS 27.0 arm64, 디스플레이 2대)
- 목표: 지금 쓰는 Spectacle 1.2 와 같은 단축키 · 같은 창 배치 동작, 메모리 사용량 최소화

## 1. 배경 (실측)

- 설치된 Spectacle: 버전 1.2, 2016-12 빌드, Intel(x86_64) 전용, Rosetta 로 실행
- 물리 메모리 141 MB
- Rosetta 지원은 macOS 27 까지(Apple 발표), 다음 macOS 에서 실행 불가 가능성
- 창 위치 계산 규칙: `/Applications/Spectacle.app/Contents/Resources/Window Position Calculations/*.js` 20개 파일
- 저장된 단축키: `~/Library/Application Support/Spectacle/Shortcuts.json` 18개

## 2. 결정 사항

- 형태: 화면 요소 없는 백그라운드 실행 파일 1개(메뉴바 아이콘 · 설정 창 없음)
  * 근거: 메모리 최소화가 목표, 화면 요소는 AppKit 비용 추가
- 단축키 수신: Carbon `RegisterEventHotKey` 우선
  * 근거: 등록한 조합만 전달받음, 모든 키 입력 경로에 끼어들지 않음
  * 키 입력 가로채기(`CGEventTap`)는 프로세스가 멈추면 전체 입력이 지연되므로 제외
  * 이벤트 루프: `NSApplication`(활성화 정책 Prohibited) 의 `run` 으로 확정
    + `CFRunLoopRun` 만으로는 Carbon 단축키 이벤트 미전달(실측)
    + Carbon 자체 루프(`ReceiveNextEvent`)는 전달되지만 `NSApplication` 은 어차피 필요(아래 항목)
    + 비용: Carbon 루프 대비 약 0.7 MB
- 창 조작: 손쉬운 사용 API(`AXUIElement`)로 맨 앞 앱의 포커스 창 위치 · 크기 변경
- 사용 가능 화면 영역: `NSScreen.visibleFrame` (메뉴바 · Dock · 노치 제외 영역)
  * `NSApplication` 생성 후에 읽어야 함: 생성 전에는 보조 디스플레이의 메뉴바 영역이 빠지지 않음(LG 높이 1440, 생성 후 1410, 실측)
  * AppKit 을 불러오는 비용: 약 2.4 MB(AppKit 없는 빌드 4.7 ~ 4.9 MB, 실측). 정확한 영역을 위해 감수
- 설정 파일: `~/Library/Application Support/jari/Shortcuts.json`, Spectacle 과 같은 형식
  * 없으면 Spectacle 의 파일을 읽기 전용으로 가져와 생성
  * 둘 다 없으면 기본값(Spectacle 기본 단축키) 사용
  * 단축키 변경은 파일 편집 후 재시작

## 3. 동작 18개

- 계산 규칙의 기준: 1장의 JS 파일 20개. 좌표는 Cocoa 기준(원점 왼쪽 아래)
- 이름은 설정 파일의 `shortcut_name` 값

| 이름 | 기본 단축키 | 동작 |
|---|---|---|
| `MoveToLeftHalf` · `MoveToRightHalf` | `alt+cmd+left` · `alt+cmd+right` | 좌 · 우 절반. 같은 키 반복 시 1/2 → 2/3 → 1/3 순환 |
| `MoveToTopHalf` · `MoveToBottomHalf` | `alt+cmd+up` · `alt+cmd+down` | 상 · 하 절반. 반복 시 1/2 → 2/3 → 1/3 순환 |
| `MoveToUpperLeft` · `MoveToUpperRight` | `ctrl+cmd+left` · `ctrl+cmd+right` | 위쪽 모서리 1/4. 반복 시 폭 1/2 → 2/3 → 1/3 순환 |
| `MoveToLowerLeft` · `MoveToLowerRight` | `ctrl+shift+cmd+left` · `ctrl+shift+cmd+right` | 아래쪽 모서리 1/4. 반복 시 폭 순환 |
| `MoveToNextThird` · `MoveToPreviousThird` | `ctrl+alt+right` · `ctrl+alt+left` | 세로 3등분 3칸, 가로 3등분 3칸을 차례로 순환 |
| `MoveToFullscreen` | `alt+cmd+f` | 사용 가능 영역 전체(macOS 전체 화면 모드 아님) |
| `MoveToCenter` | `alt+cmd+c` | 크기 유지, 가운데 배치 |
| `MoveToNextDisplay` · `MoveToPreviousDisplay` | `ctrl+alt+cmd+right` · `ctrl+alt+cmd+left` | 옆 디스플레이로 이동. 들어가면 가운데, 안 들어가면 영역 전체 |
| `MakeLarger` · `MakeSmaller` | `ctrl+alt+shift+right` · `ctrl+alt+shift+left` | 크기 단계 조절(`SpectacleWindowSizeAdjuster.js` 규칙) |
| `UndoLastMove` · `RedoLastMove` | `alt+cmd+z` · `alt+shift+cmd+z` | 창별 이동 기록 되돌리기 · 다시 실행 |

- Spectacle 과 다른 점
  * 메뉴바 아이콘 · 설정 창 · 자동 업데이트 없음
  * 앱별 사용 안 함 목록 없음
  * 되돌리기 기록 단위: 창별(Spectacle 은 앱별). 창당 50단계, 창 32개까지 보관
  * 동작 실패 시 경고음 없음, 사유 한 줄 출력
  * macOS 전체 화면 모드의 창은 조작하지 않음
  * 창이 요청한 크기를 거부하면: 크기 변경 없이 사용 가능 영역 안으로만 이동

## 4. 자료 구조 · 모듈

- 원칙: 계산은 순수 함수, 시스템 호출은 경계 모듈에 한정, 상태마다 소유자 1곳

```rust
// geometry.rs — 순수 계산, Cocoa 좌표
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
pub fn place(placement: Placement, window: Rect, visible: Rect) -> Rect;
pub fn move_to_display(window: Rect, dest: Rect) -> Rect;

// action.rs — 동작 표 1곳
pub struct ActionSpec { pub action: Action, pub config_name: &'static str, pub cli_name: &'static str, pub default_binding: &'static str }
pub const ACTIONS: [ActionSpec; 18];

// keys.rs — "alt+cmd+left" 해석
pub struct Binding { pub key_code: u32, pub modifiers: Modifiers }
```

- `Action`: 배치 계산(`Placement`) · 디스플레이 이동 · 기록(되돌리기 · 다시 실행)을 구분하는 열거형
- 동작 표 1곳: 설정 이름 · 명령 이름 · 기본 단축키를 한 표로 관리, 설정 해석 · 명령 · 단축키 등록이 같은 표 참조
- 모듈
  * `geometry`: 3장의 계산 전부, 입출력 없음
  * `action` · `keys` · `config`: 동작 표, 단축키 문자열 해석, 설정 파일 읽기 · 가져오기
  * `screens`: 디스플레이별 사용 가능 영역, Cocoa 좌표와 손쉬운 사용 좌표(원점 왼쪽 위) 변환
  * `ax`: 대상 창 찾기, 위치 · 크기 읽기 · 쓰기
  * `history`: 창별 되돌리기 · 다시 실행 기록(길이 제한)
  * `hotkeys`: 단축키 등록, 눌림을 `Action` 으로 전달
  * `main`: 명령 해석, 실행 루프
- 명령
  * `jari run [--pid <PID>] [--config <경로>]`: 단축키 대기. `--pid` 지정 시 맨 앞 창 대신 그 프로세스의 창을 대상으로 함(검증용). `--config` 지정 시 그 파일의 단축키 사용
  * `jari do <동작>... [--pid <PID>]`: 동작을 순서대로 실행 후 종료. 여러 개를 주면 한 프로세스 안에서 기록 공유(되돌리기 검증용)
  * `jari frame [--pid <PID>]`: 대상 창 위치 · 크기 출력
  * `jari screens`: 디스플레이별 사용 가능 영역 출력
  * `jari check`: 손쉬운 사용 권한 상태 출력
- 권한이 없을 때
  * `do` · `frame`: 안내 문구 출력 후 종료 코드 1, 창 조작 시도 없음
  * `check`: 상태만 출력, 권한 요청 창 표시 없음
  * `run`: 종료하지 않음
    + 시작 시 macOS 권한 요청 창을 1회 표시, 안내 문구 출력
    + 단축키는 등록한 채 대기, 주기 확인 없음(대기 CPU 0 유지)
    + 권한 없이 단축키가 눌리면 창 조작 없이 사유 한 줄 출력
    + 권한 상태는 눌릴 때마다 조회, 시작 시 값 보관 없음
    + 근거: 로그인 시 자동 실행되는 프로세스는 권한 없이 시작하므로, 종료하면 재시작 반복 발생
  * `run` 시작 시 권한 유무 한 줄 출력(로그 확인용)

## 5. 메모리 · CPU 예산 (측정 전 확정)

- 물리 메모리(phys_footprint): 단축키 대기 상태 10 MB 이하
  * 초과 시: 원인을 `footprint` · `vmmap --summary` 로 확인 후 수정 또는 원인 보고
  * 비교 측정: `NSScreen` 을 쓰지 않는 빌드의 값(AppKit 비용 분리)
- CPU: 대기 중 30초 동안 CPU 시간 증가 0 (주기 작업 없음)
  * 실측 후 판정 기준 보완: 같은 30초 동안 아무 일도 하지 않는 AppKit 프로세스의 증가분과 차이 1 ms 미만
  * 근거: 창 서버에서 오는 외부 깨움이 대기 중인 모든 AppKit 프로세스에 같이 발생(원인 미확인), jari 자체 타이머 없음
- 릴리스 프로필: `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`

## 6. 테스트 · 검증

- 계산 일치 검사
  * Spectacle 의 JS 파일을 시스템 `jsc` 로 실행한 결과와 `geometry::place` 결과 비교
  * 입력: 디스플레이 2대의 실제 영역과 무작위 창 위치 · 크기, 동작마다 200건 이상
  * Spectacle 이 설치되지 않은 환경에서는 건너뜀
- 단위: 단축키 문자열 해석, 설정 파일 읽기 · 가져오기 · 기본값, 좌표 변환, 기록 되돌리기 · 다시 실행
- 실기(시험용 창 한정)
  * 검사 스크립트가 직접 띄운 시험용 창만 대상
  * 동작 18개 실행 후 창 위치 · 크기를 손쉬운 사용 API 로 읽어 기대값과 비교
  * 반복 순환(1/2 → 2/3 → 1/3), 디스플레이 이동, 되돌리기 · 다시 실행 포함
  * 단축키 경로: Spectacle 이 쓰지 않는 임시 조합을 등록, 키 이벤트를 합성해 전달 확인
  * 실행 중인 Spectacle · 다른 앱의 창 조작 없음
- 측정: 대기 상태 물리 메모리 5회, CPU 시간 30초

## 7. 설치 · 전환 (사용자 승인 후 진행)

- 실행 파일 복사: `~/.local/bin/jari`
- 서명: 키체인의 Apple Development 인증서로 서명(다시 빌드해도 권한 유지), 미승인 시 임시 서명
- 손쉬운 사용 권한: `jari run` 이 띄운 권한 요청 창에서 시스템 설정을 열어 사용자가 직접 허용
- 로그인 시 자동 실행: `~/Library/LaunchAgents/local.jari.plist` 등록
- Spectacle 종료와 Spectacle 의 로그인 시 실행 해제(같은 단축키를 두 프로세스가 모두 받아 창이 두 번 움직임, 실측)
- 되돌리기: LaunchAgent 해제 후 Spectacle 재실행. Spectacle.app 은 삭제하지 않음

## 8. 범위 밖

- 메뉴바 아이콘, 단축키 설정 화면
- 앱별 사용 안 함 목록
- 리소스 모니터(salpi)와의 통합: 메뉴바 형태 측정 결과 확인 후 결정

## 9. 측정 결과 (2026-12-15, 커밋 `8a58ae6`)

- 테스트: 49건 통과(단위 47, 계산 일치 2), 빌드 · clippy · fmt 경고 0건
- 계산 일치 검사: 66,000건 일치
  * 배치 동작마다 3,000건, 디스플레이 이동마다 12,000건
  * 영역 5종: 실제 디스플레이 2대, 홀수 · 소수 · 음수 좌표의 고정 영역 3종
- 실기 검사(`scripts/verify-real.sh`): 57건 통과
  * 동작 18개, 반복 순환, 디스플레이 이동, 되돌리기 · 다시 실행
  * 임시 단축키 5개(`ctrl+alt+shift+cmd+F13` ~ `F17`) 등록 후 합성 키 이벤트로 전달 확인
- 대기 상태 물리 메모리: 7,249 ~ 7,393 KB(실행 2회, 각 5회), 예산 10 MB 충족
  * 구성: 프레임워크 초기화가 대부분(malloc 약 3.2 MB, 이미지 약 700개의 데이터 영역 약 1.5 MB)
  * 비교: Carbon 루프 빌드 6.4 ~ 6.6 MB, AppKit 없는 빌드 4.7 ~ 4.9 MB(서브에이전트 측정, 재확인 안 함)
- 대기 CPU: 30초 동안 +94 ~ +132 µs, 같은 시간 아무 일도 하지 않는 AppKit 프로세스 +117 ~ +141 µs(실행 2회)
- 실행 파일: 422,032 바이트
- 이벤트 루프별 단축키 전달(임시 조합 `ctrl+alt+shift+cmd+F19`, 각 3회, 서브에이전트 측정)
  * `CFRunLoopRun`: 0회
  * `NSApplication` 생성 후 `CFRunLoopRun`: 0회
  * Carbon `ReceiveNextEvent` 루프: 3회
  * `NSApplication` 의 `run`: 3회
- 미확인
  * 디스플레이 연결 · 해제 시 영역 갱신
  * ANSI 가 아닌 키보드 배열
  * 재로그인 후 자동 시작(등록 직후 시작은 확인)
  * 다시 빌드해 재설치한 뒤 손쉬운 사용 권한 유지 여부

## 10. 설치 결과 (2026-12-15, 커밋 `f9d80f2`)

- 설치: `scripts/install.sh` 1회 실행
  * `~/.local/bin/jari`, Apple Development 인증서 서명 유효(식별자 `local.jari`)
  * `~/Library/LaunchAgents/local.jari.plist` 등록, 비정상 종료 시에만 재시작
  * 로그 `~/Library/Logs/jari.log`
- 설정: Spectacle 의 `Shortcuts.json` 에서 18개를 가져와 생성, 원본과 일치
- 권한 없이 시작한 `run`
  * 종료 없이 대기, 권한 없는 상태에서 단축키 18개 등록 성공
  * 사용자가 손쉬운 사용 허용 후 재시작 없이 동작(같은 프로세스, 실행 횟수 1)
- 실제 키보드 입력: 사용자 단축키 5회(우 · 좌 · 상 · 하 절반, 전체), 기록된 위치 · 크기가 LG 디스플레이 영역 기준 계산값과 일치, 실패 0건
- 설치본 물리 메모리: 권한 허용 전 7,041 KB(5회), 실사용 후 7,217 ~ 7,265 KB(5회)
- Spectacle: 종료 확인, 앱은 삭제하지 않음. 로그인 항목 제거는 사용자 수행

## 11. 메뉴바 항목 (2026-12-15 추가)

- 배경: 사용자 요청 — jari 를 메뉴바에 표시. 2장의 "화면 요소 없음" 결정을 사용자 선택으로 변경
- 형태: `NSStatusItem` 글자 1개(`◧`) + `NSMenu`
  * 그림(`NSImage`) · 창 · 설정 화면 없음(그래픽 메모리 회피, salpi-bar 와 같은 원칙)
  * Dock 아이콘 없음
- 메뉴 구성(위에서 아래)
  * 동작 18개, Spectacle 메뉴와 같은 묶음 순서, 묶음 사이 구분선
    + 가운데 · 전체
    + 왼쪽 절반 · 오른쪽 절반 · 위 절반 · 아래 절반
    + 왼쪽 위 · 왼쪽 아래 · 오른쪽 위 · 오른쪽 아래
    + 다음 디스플레이 · 이전 디스플레이
    + 다음 3등분 · 이전 3등분
    + 크게 · 작게
    + 되돌리기 · 다시 실행
  * 줄마다 설정된 단축키를 메뉴 오른쪽 자리에 표시(설정 파일 값 그대로)
  * 줄을 누르면 그 동작 실행. 대상은 단축키와 같음(맨 앞 앱의 포커스 창, `--pid` 지정 시 그 프로세스)
  * 손쉬운 사용 권한 상태 1줄. 권한이 없으면 `권한 요청…` 항목 표시
  * `설정 파일 열기`: `Shortcuts.json` 을 기본 편집기로 열기
  * `종료`
- 동작 이름(한국어)은 동작 표(`ACTIONS`)에 열 1개 추가, 메뉴가 같은 표 참조
- 실행 인자 `--faceless`: 메뉴바 항목 없이 실행(이전 형태 유지, 메모리 비교용)
- 예산(측정 전 확정, 프로토타입 값 기준: 빈 메뉴바 항목 12.3 ~ 13.0 MB, 메뉴를 연 뒤 +5 ~ 7 MB)
  * 메뉴를 연 적 없는 대기 상태: 14 MB 이하
  * 메뉴를 열었다 닫은 뒤: 20 MB 이하
  * `--faceless`: 10 MB 이하(5장 그대로)
  * 대기 CPU: 5장 기준 그대로(글자가 바뀌지 않으므로 다시 그리기 없음)
- 검증
  * 실기: 메뉴바 항목 글자 읽기, 메뉴 줄 18개와 단축키 표시 확인, 줄을 눌러 시험용 창(`--pid`)이 기대 위치로 이동하는지 확인
  * 기존 실기 검사 57건 유지
  * 맨 앞 앱 대상으로 메뉴에서 실행하는 경로는 자동 검사에서 제외(사용자 창을 움직일 위험), 사용자 확인 항목
- 설치: `scripts/install.sh` 재실행(같은 인증서 · 식별자로 서명), 재설치 후 손쉬운 사용 권한 유지 여부 확인

## 12. 메뉴바 항목 결과와 맨 앞 앱 조회 수정 (2026-12-15, 커밋 `1a8a9a4`)

- 메뉴바 항목(11장)
  * 활성화 정책: 메뉴바 항목이 있을 때 Accessory, `--faceless` 는 Prohibited 유지
  * 단축키 표시: 메뉴 항목의 키 표시 자리 사용. 메뉴가 키 입력을 처리하지 않도록 메뉴 대리자에서 차단, 단축키 처리는 Carbon 등록 1곳
  * 동작 표에 묶음 · 한국어 이름 열 추가, 메뉴가 같은 표 참조
  * 테스트 58건 통과, 실기 검사 통과 62건 · 실패 0건 · 건너뜀 6건(두 번째 디스플레이 필요, 측정 시 내장 화면만 연결)
  * 물리 메모리: 메뉴를 연 적 없음 12,048 ~ 12,144 KB(예산 14 MB), 열었다 닫은 뒤 18,816 ~ 18,912 KB(예산 20 MB), `--faceless` 6,848 ~ 6,992 KB(예산 10 MB)
  * 재설치 후 손쉬운 사용 권한 유지 확인(같은 인증서 · 식별자 서명, 2회)
- 맨 앞 앱 조회 버그
  * 증상: 설치본 로그에서 단축키 18회 중 12회 실패(`AXFocusedApplication`, AXError -25212)
  * 원인: 시스템 전체 요소의 `AXFocusedApplication` 조회 실패. cmux · Chrome 이 맨 앞일 때 모두 재현(같은 시각 작업 공간의 맨 앞 프로세스 pid 로는 포커스 창 조회 성공)
  * 수정: `NSWorkspace` 의 맨 앞 프로세스 pid 로 앱 요소 생성
  * 놓친 이유: 실기 검사가 `--pid` 로 시험용 창만 지정, 맨 앞 앱 경로는 검사 밖
  * 재발 방지: 실기 검사에 `--pid` 없이 맨 앞 창의 위치 · 크기를 읽는 확인 추가(읽기 전용)
  * 같은 시각 비교: 수정 전 설치본 실패(종료 코드 1), 수정본 성공
- 미확인
  * 메뉴 줄을 눌러 맨 앞 앱의 창을 움직이는 경로(자동 검사 제외), 수정 후 실제 단축키 입력
  * 디스플레이 이동 6건(두 번째 디스플레이 연결 시 재실행)
  * `설정 파일 열기` · `종료` · `권한 요청…` 실제 클릭
