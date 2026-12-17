# macutils

맥 도구 4종 저장소와 설치 도구 `macutils`. 명령 1개로 원하는 도구만 설치 · 추가 설치 · 제거.

기존 `hankey` 저장소에 나머지 도구 3종을 합친 저장소. HanKey 소스는 `apps/hankey`.

## 도구

| 도구 | 역할 | 종류 | 설치 위치 | 자동 실행 | 권한 |
|---|---|---|---|---|---|
| jari | 단축키 창 배치 (Spectacle 대체) | 실행 파일 | `~/.local/bin/jari` | LaunchAgent `local.jari` | 손쉬운 사용 |
| salpi | 리소스 모니터 (터미널 대시보드 · 메뉴바) | 실행 파일 2개 | `~/.local/bin/salpi`, `salpi-bar` | LaunchAgent `local.salpi-bar` | 없음 |
| wheelflip | 마우스 휠 스크롤 방향 반전 | 앱 묶음 | `/Applications/WheelFlip.app` | 앱이 직접 등록 (로그인 항목) | 손쉬운 사용 |
| hankey | 한영 전환 키 지정 | 앱 묶음 | `/Applications/HanKey.app` | 앱이 직접 등록 (로그인 항목) | 손쉬운 사용 |

- 도구별 상세: `apps/<도구>/README.md`
- 도구별 스펙: `specs/`

## 준비

- macOS 13 이상
- Rust(`cargo`), Swift(Xcode 또는 Command Line Tools)
- 그 밖의 추가 설치 없음: `bash` · `codesign` · `plutil` · `ditto` 등 macOS 기본 도구만 사용

## 사용

```sh
./macutils status                    # 상태 확인
./macutils install                   # 목록에서 골라 설치
./macutils install jari salpi        # 지정한 도구만 설치
./macutils remove hankey             # 제거, 설정 · 로그 보존
./macutils remove hankey --purge     # 제거, 설정 · 로그도 삭제
```

- `install`: 빌드 → 서명 → 설치 → 자동 실행 등록 → 시작
  * 도구 생략 시 번호 목록 표시, 번호 여러 개 또는 `a`(전체) 입력
  * 이미 설치된 도구는 새 빌드로 교체(업데이트)
  * 같은 명령을 다시 실행해도 같은 최종 상태
  * 추가 설치: 원하는 도구만 다시 `install`
- `remove`: 종료 → 자동 실행 해제 → 설치 파일 삭제
  * 앱은 종료 요청(Apple Event)으로 정상 종료, 5초 안에 안 끝나면 강제 종료
  * 첫 종료 요청 때 터미널의 "다른 앱 제어" 허용 창이 뜰 수 있음
  * 기본은 설정 · 로그 보존, `--purge` 는 도구 목록 표의 `data` 경로까지 삭제
  * 손쉬운 사용 목록 · 로그인 항목의 남은 항목은 시스템 설정에서 직접 삭제
- `status`: 도구별 설치 여부, 설치 버전(커밋), 실행 여부, 자동 실행 등록, 서명 종류
  * 설치 버전 기록: `~/Library/Application Support/macutils/<도구>`
  * 이 도구로 설치하지 않은 설치본은 "기록 없음" 표시
  * 설치 위치 밖에서 실행 중인 프로세스도 경로와 함께 표시
  * 앱이 직접 등록하는 로그인 항목은 확인 불가

## 서명

- 인증서 선택 순서
  * 환경 변수 `MACUTILS_SIGN_IDENTITY` (인증서 해시 또는 이름)
  * 키체인의 첫 번째 코드 서명 인증서
  * 둘 다 없으면 임시 서명(ad-hoc), 경고 출력
- 손쉬운 사용 권한은 서명에 묶임
  * 인증서 서명: 업데이트해도 권한 유지
  * 임시 서명: 업데이트마다 권한을 다시 켜야 함
- 서명 식별자는 도구 목록 표의 값 유지(`local.jari` 등), 바꾸면 권한을 다시 켜야 함
- 인증서 이름 · 해시는 저장소에 적지 않음

## 도구 추가 (도구 목록 표)

- `apps/<이름>/` 에 소스 추가
- `tools.conf` 에 `[이름]` 블록 1개 추가, 설치 도구 코드 수정 없음
- 설치 도구는 실행할 때마다 표를 검사, 잘못된 항목은 실행 전에 거부

| 항목 | 값 |
|---|---|
| `desc` | 한 줄 설명 |
| `kind` | `bin`: 실행 파일, `~/.local/bin` 에 설치 / `app`: 앱 묶음, `/Applications` 에 설치 |
| `build` | `apps/<이름>` 에서 실행할 빌드 명령 |
| `file` | 산출물 경로(`apps/<이름>` 기준)와 서명 식별자. 실행 파일은 여러 줄 가능, 앱 묶음은 1줄(식별자 = `CFBundleIdentifier`) |
| `autostart` | `agent <라벨>`: LaunchAgent / `self`: 앱이 직접 등록 / `none` |
| `run` | `agent` 의 실행 명령, 첫 단어는 `file` 의 실행 파일 이름 |
| `log` | `agent` 의 출력 로그, 홈 기준 경로 |
| `access` | `accessibility` / `none` |
| `data` | 설정 · 로그 경로, 홈 기준, `--purge` 때만 삭제, 여러 줄 가능 |

## 검사

- `./check.sh`: 시험 모드 자동 검사(스펙 7장), 마지막 줄 `RESULT: PASS` 또는 `RESULT: FAIL`
  * 임시 폴더에 설치, 임시 서명만 사용
  * 전체 설치 · 1종 설치 · 추가 설치 · 제거 · `--purge` 제거 · 같은 설치 2회 · 단계별 `status` 확인
  * 실제 설치 위치 · 실행 중인 프로세스가 그대로인지 함께 확인
- 시험 모드: `./macutils --test-root <폴더> <명령>`
  * 설치 위치 3곳과 홈 기준 경로(설정 · 로그 · 설치 기록)를 `<폴더>` 아래로 변경
  * launchd · 앱 실행 · 종료는 `<폴더>/calls.log` 에 기록만 함, 키체인 조회 안 함
  * `--test-root` 값이 절대 경로의 기존 폴더가 아니면 실행 거부
- 도구별 테스트
  * `apps/jari`, `apps/salpi`: `cargo test`
  * `apps/wheelflip`, `apps/hankey`: `swift test`

## 저장소 구성

- `apps/<도구>/`: 도구별 소스, 도구 안의 구조 · 빌드 방법은 그대로
- `specs/`: 도구별 스펙과 이 저장소 스펙(`specs/macutils`)
- `macutils`: 설치 도구
- `tools.conf`: 도구 목록 표
- `check.sh`: 자동 검사
- 이력: jari · salpi · hankey 는 기존 커밋 그대로 포함(`git subtree add`), wheelflip 은 커밋 1개

## 이름 바꾸기

- 저장소 폴더 이름
- 설치 도구 파일 이름 `macutils`
- 설치 도구 안 `NAME=` 상수: 환경 변수 이름 · 설치 기록 폴더가 여기서 정해짐
- `check.sh` 의 `TOOL=` 줄, 이 문서의 명령 예시
