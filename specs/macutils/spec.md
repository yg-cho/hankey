# macutils — 맥 도구 4종 통합 저장소와 설치 도구

## 1. 목표

- 맥 도구 4종을 git 저장소 1개로 관리
- 명령 1개로 원하는 도구만 설치 · 추가 설치 · 제거
- 사용자: 현재 본인 1명. 이후 팀원 · 공개 배포 가능성 있음(이번 범위 밖, 9장)
- 이름: `macutils` 로 확정(2026-12-17, 사용자 결정). 설치 명령 `macutils`, 로컬 폴더 `MacUtils`

## 2. 대상 도구 (2026-12-16 실측)

| 도구 | 역할 | 언어 | 산출물 | 자동 실행 | 권한 |
|---|---|---|---|---|---|
| jari | 창 배치 | Rust | 실행 파일 `jari` | LaunchAgent `local.jari` | 손쉬운 사용 |
| salpi | 리소스 모니터 | Rust | 실행 파일 `salpi`, `salpi-bar` | LaunchAgent `local.salpi-bar` | 없음 |
| wheelflip | 마우스 스크롤 방향 전환 | Swift | `WheelFlip.app` | 앱이 직접 등록(SMAppService) | 손쉬운 사용 |
| hankey | 한영 전환 키 | Swift | `HanKey.app` | 앱이 직접 등록(SMAppService) | 손쉬운 사용 |

- 현재 위치: `/Users/ygcho/Desktop/source/{jari,salpi,wheelflip,hankey}`
- 이력: jari 커밋 22개, salpi 34개, hankey 1개(GitHub 원격 있음), wheelflip 은 git 없음

## 3. 저장소 구성

- `apps/<도구>/`: 도구별 소스. 도구 안의 구조 · 빌드 방법은 그대로 유지
- `specs/`: 저장소 밖에 있던 스펙 5개(`jari`, `salpi`, `salpi-bar`, `wheelflip-menubar-app`, `hankey-menubar-app`)와 이 스펙
- `macutils`: 설치 도구(저장소 최상위 실행 파일 1개)
- `README.md`: 도구 목록, 설치 · 제거 방법
- 이력 보존: jari · salpi · hankey 의 기존 커밋을 통합 저장소 이력에 포함. wheelflip 은 커밋 1개로 추가
- 빌드 산출물(`target`, `.build`, `dist`)은 저장소에 넣지 않음
- 기존 폴더 4개는 전환(8장)이 끝나 사용자가 확인할 때까지 그대로 둠

## 4. 도구 목록 표 (설치 도구의 단일 기준)

- 도구마다 선언 1건. 설치 도구는 이 표만 읽고 동작, 도구별 분기 코드 금지
- 항목
  * 이름, 한 줄 설명
  * 종류: 실행 파일 / 앱 묶음
  * 빌드 명령, 산출물 경로
  * 설치 위치
  * 자동 실행: LaunchAgent(라벨) / 앱이 직접 등록 / 없음
  * 필요한 권한: 손쉬운 사용 / 없음
  * 서명 식별자(권한이 서명에 묶이므로 현재 값 유지: `local.jari` 등)
  * 설정 · 로그 경로(제거 시 처리 대상)

## 5. 설치 도구 명령

- `macutils status`: 도구별 설치 여부, 설치된 버전(커밋), 실행 중 여부, 자동 실행 등록 여부, 서명 종류
- `macutils install [도구…]`: 빌드 → 서명 → 설치 → 자동 실행 등록 → 시작
  * 도구를 지정하지 않으면 목록에서 고르는 화면 표시
  * 이미 설치된 도구는 교체(업데이트)
  * 같은 명령을 다시 실행해도 같은 최종 상태
- `macutils remove <도구…> [--purge]`: 종료 → 자동 실행 해제 → 설치 파일 삭제
  * 기본은 설정 · 로그 보존, `--purge` 는 함께 삭제
  * 삭제 대상은 표에 선언된 경로만
- 설치 위치 기본값
  * 실행 파일: `~/.local/bin`
  * 앱 묶음: `/Applications`
  * LaunchAgent: `~/Library/LaunchAgents`

## 6. 서명

- 인증서 선택 순서
  * 환경 변수로 지정한 인증서
  * 키체인의 첫 번째 코드 서명 인증서
  * 없으면 임시 서명, 이 경우 업데이트마다 권한을 다시 켜야 한다는 경고 출력
- 인증서 이름 · 개인 경로를 저장소에 적지 않음

## 7. 검증

- 시험 모드: 설치 위치 3곳을 임시 폴더로 바꾸고 launchd · 앱 실행을 건드리지 않는 모드 제공
- 자동 검사(시험 모드, 임시 서명)
  * 4종 모두 통합 저장소에서 빌드
  * 전체 설치 → 표의 산출물이 모두 제자리에 있음
  * 1종만 설치, 추가 설치, 제거, `--purge` 제거 각각 확인
  * 같은 설치를 2회 실행해도 결과 동일
  * `status` 가 각 단계의 상태를 정확히 표시
- 도구별 기존 테스트(`cargo test`, `swift test`)가 통합 저장소에서 통과
- 실제 시스템(설치본, LaunchAgent, `/Applications`, 권한)은 이 단계에서 건드리지 않음

## 8. 전환 (2026-12-17 완료, 결과는 11장)

- 실행 중인 4종을 통합 설치 도구로 다시 설치
- WheelFlip · HanKey 를 인증서로 다시 서명: 손쉬운 사용 권한을 1회 다시 켜야 함
- HanKey 를 소스 폴더(`hankey/dist`)에서 `/Applications` 로 이동, 로그인 항목 재등록
- 기존 폴더 4개 정리는 사용자 결정

## 9. 이번 범위 밖

- GitHub 업로드, 공개 여부, 기존 `hankey` 원격 저장소 처리
- Homebrew 배포, 배포용 인증서(Developer ID) · 공증
- 라이선스 통일(현재 hankey 만 MIT)
- 그래픽 설치 화면, 상주하는 관리 앱

## 10. 1단계 결과 (2026-12-16, 저장소 구성과 설치 도구)

- 저장소: `~/Desktop/source/MacUtils`, 커밋 67개(가져온 이력 57개, 병합 3개, 신규 7개), 원격 없음
  * 이력 가져오기: `git subtree add`(압축 없음), 기존 커밋 해시 유지
  * 기존 폴더 4개 변경 없음 확인(HEAD · 작업 트리 동일)
- 구성: `apps/` 4종, `specs/` 6개, 설치 도구 `macutils`, 도구 목록 표 `tools.conf`, 자동 검사 `check.sh`
  * 3장 목록에 없던 파일 2개 추가: `tools.conf`, `check.sh`
- 도구 목록 표: 도구마다 `[이름]` 묶음 1개, `키 = 값` 줄
  * 키: `desc`, `kind`, `build`, `file`(경로 + 서명 식별자), `autostart`, `run`, `log`, `access`, `data`
  * 설치 위치는 별도 항목 없이 `kind` 에서 결정(실행 파일 `~/.local/bin`, 앱 `/Applications`)
  * 실행마다 표 검증: 모르는 키, 잘못된 값, 절대 경로 · `..` 거부
- 시험 모드: 첫 인자 `--test-root <폴더>`. 환경 변수가 아닌 인자라 실수로 켜지거나 꺼지지 않음
  * 시스템 명령은 `act`(기록만 함) · `probe`(아무것도 보지 않음) 두 함수로만 호출
  * 5장의 3곳에 더해 홈 기준 경로(설정 · 로그)도 임시 폴더로 이동
- 검증(재실행 확인)
  * `check.sh`: 74건 통과. 실행 전후 실제 설치 위치와 실행 중인 4종 pid 동일
  * 도구별 테스트: jari 58건, salpi 111건, wheelflip 7건, hankey 17건 통과
  * 실제 `status`(읽기 전용): jari 인증서 서명, salpi · wheelflip 임시 서명, hankey 는 설치 위치 밖(`hankey/dist`)에서 실행 중으로 표시
- 5장과 다른 점
  * `status` 는 `launchctl` 을 부르지 않음. LaunchAgent 등록 여부는 plist 존재와 경로 일치로 판단
  * 앱이 직접 등록한 로그인 항목은 밖에서 확인 · 해제 불가, 안내만 출력
  * 앱 종료는 종료 요청을 먼저 보내고 5초 뒤에만 강제 종료(HanKey 가 종료 시 키 매핑을 되돌리기 때문)
  * salpi 서명 식별자를 `local.salpi`, `local.salpi-bar` 로 지정(현재는 링커 기본값)
- 미확인: 실제 모드의 설치 · 제거 전체(8장 전환에서 처음 실행)
- 공개 전 처리할 것
  * 커밋 67개 중 66개에 실명과 회사 이메일(전역 git 설정)
  * salpi 테스트의 예시 IP 1곳, 예시 사용자 이름 2곳
  * 라이선스: hankey 만 MIT

## 11. 전환 결과 (2026-12-17, 실제 모드 설치 첫 실행)

- 실행: `macutils install` 을 jari, salpi, wheelflip, hankey 순서로 1개씩 실행, 4회 모두 종료 코드 0
- 사전 백업: 기존 설치본 5개와 LaunchAgent plist 2개(세션 임시 폴더, 재부팅 시 소멸 가능)
- 도구별 결과(실측)
  * jari: 인증서 서명, 지정 요구사항이 교체 전과 동일, 로그에 `손쉬운 사용 권한 있음` · `단축키 18개 등록`, `jari frame` 종료 코드 0
  * salpi: `salpi` · `salpi-bar` 인증서 서명(식별자 `local.salpi`, `local.salpi-bar`), 메뉴바 표시 형식 `bars` 유지
  * wheelflip: 종료 요청으로 정상 종료 후 교체, 인증서 서명, 메뉴 상태 `손쉬운 사용 권한이 필요합니다`, `로그인 시 실행` 켜짐
  * hankey: `hankey/dist` 실행본을 종료 요청으로 정상 종료, `/Applications/HanKey.app` 설치, 키 매핑(오른쪽 Command → F18) 복원, 설정 유지, 메뉴 상태 `동작 중 — 오른쪽 Command · 키를 뗄 때 전환`(교체 전과 같은 방식)
- LaunchAgent plist 2개: 교체 전과 내용 동일
- HanKey 로그인 항목: 앱 메뉴의 `로그인 시 실행` 을 끄고 다시 켜서 새 위치로 재등록(메뉴 표시로 확인)
- 메모리(메뉴를 열기 전, 같은 날 옛 빌드와 새 빌드를 차례로 실행해 비교)
  * salpi-bar: 옛 빌드 13.7~14.1MB, 새 빌드 13.6~13.8MB
  * jari: 옛 빌드 13.0~13.1MB, 새 빌드 12.9~13.0MB, LaunchAgent 로 재시작한 설치본 13.0~13.1MB
  * 12-15 측정(12.0~12.3MB)보다 약 1~2MB 높음. 옛 빌드도 같은 값이라 빌드 차이가 아님, 원인 미확인
- 사용자 조치 필요
  * WheelFlip: 시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용 에서 스위치 켜기
  * HanKey: 지금 방식 그대로면 조치 없음. `누르는 즉시 전환` 을 쓸 때만 손쉬운 사용 권한 필요
- 미확인
  * 재로그인 후 HanKey 가 `/Applications` 사본으로 실행되는지(`macutils status` 로 확인 가능)
  * WheelFlip 권한 허용 후 동작, 이후 재설치에서 WheelFlip · HanKey 권한 유지 여부
  * `macutils remove` 의 실제 모드, 목록에서 고르는 화면
- 기존 폴더 4개(`jari`, `salpi`, `wheelflip`, `hankey`): 그대로 보존. 이후 수정은 `MacUtils/apps/` 에서만 진행

