# Spec: salpi — 맥북 리소스 모니터 (터미널 미니 대시보드)

- 작성일: 2026-12-15
- 대상: 새 프로젝트 `salpi/` (Rust 1.100 · ratatui · sysinfo 0.40, 개발 환경 macOS 27.0 arm64)
- 목표: 맥북의 CPU · 메모리 · 디스크 · 네트워크 사용량 표시, 실행 중인 프로세스 제어, 도구 자체 메모리 사용량 최소화

## 1. 결정 사항

- 형태: 터미널 화면(TUI) 실행 파일 1개
  * 근거: 창 · 웹뷰 방식은 그래픽 자원을 올려 메모리 목표와 충돌
  * 메뉴바 요약 표시는 범위 밖(8장), 수집 모듈을 그대로 재사용 가능한 구조로 대비
- 수집 백엔드: `sysinfo` 0.40 + macOS 전용 값만 `libc` 직접 호출
  * 실측(프로토타입 1회, 30초, 프로세스 약 650개): 물리 메모리 사용량 4.7 MB 유지
  * 실측: 전체 프로세스 갱신 평균 9.4 ms, 최대 15.9 ms
  * 판정 기준(측정 전 확정): 백엔드 단독 8 MB 이하면 채택
- 권한: 일반 사용자 실행 기본
  * 실측: 다른 사용자 소유 프로세스 205개는 이름만 조회 가능(메모리 · CPU · 부모 · 시작 시각 없음)
  * `sudo salpi` 실행 시 전체 조회 · 제어 가능
- 스레드: 단일 스레드, 비동기 런타임 미사용

## 2. 화면 구성

- 상단 요약 4칸: CPU · MEM · DISK · NET
  * 폭 100칸 이상: 가로 4칸
  * 폭 100칸 미만: 2 × 2
- CPU 칸
  * 전체 사용률(%)
  * 최근 60개 표본 추이 그래프
  * 코어별 사용률 막대
  * 부하 평균 1분 · 5분 · 15분
- MEM 칸
  * 사용량 / 전체
  * 메모리 압력 3단계(정상 · 주의 · 위험), `kern.memorystatus_vm_pressure_level` 값 1 · 2 · 4 대응
  * 스왑 사용량 / 전체
  * 최근 60개 표본 추이 그래프
- DISK 칸
  * 시스템 볼륨(`/`) 사용량 / 전체, 사용률(%)
  * 읽기 · 쓰기 속도(초당 바이트)
  * `/Volumes/*` 외부 볼륨은 한 줄씩 추가 표시
  * `/System/Volumes/*` 는 시스템 내부 볼륨이므로 제외(`Data` 볼륨은 `/` 와 같은 용량 값)
- NET 칸
  * 받기 · 보내기 속도(초당 바이트), `en*` 인터페이스 합계
  * 최근 60개 표본 추이 그래프
  * `lo*` 는 기기 내부 통신이므로 제외
  * `utun*`(VPN)은 `en*` 통과분과 중복이므로 제외
  * `awdl*`(AirDrop 등 기기 간 직접 통신) 미집계는 알려진 한계
- 하단 프로세스 표: PID · 이름 · 사용자 · CPU% · 메모리 · 상태
  * 메모리 값: 물리 메모리 사용량(phys_footprint), 활성 상태 보기 · `top` 과 같은 기준
  * 근거(실측): 스왑 17.7 GB 사용 중인 환경에서 상주 크기(RSS)는 181 MB, 실제 사용량은 1,466 MB 인 프로세스 확인
  * 조회 불가 프로세스(다른 사용자 소유): 값 자리에 `-`, 흐린 색, 정렬 시 항상 맨 뒤
  * 기본은 조회 불가 프로세스 숨김, `a` 로 전환
- 맨 아래 한 줄: 키 안내 또는 마지막 제어 결과
- 작은 화면 대응(미니 모드)
  * 표에 5줄 미만이 남으면 표를 숨기고 요약 4칸만 표시
  * 최소 크기 40 × 8 미만이면 "창을 키워 주세요" 한 줄 표시
- 갱신 주기
  * 요약 값: 1초(`--interval <ms>` 로 변경, 최소 250)
  * 프로세스 목록: 요약 2회마다 1회
  * 디스크 용량 · 볼륨 목록: 요약 10회마다 1회
  * 디스크 읽기 · 쓰기 속도: 요약마다
  * 근거(실측): 볼륨 목록 갱신 1회 약 40 ms, 매초 갱신 시 salpi CPU 사용의 90% 차지

## 3. 키

| 키 | 동작 |
|---|---|
| `↑` `↓` `j` `k` | 선택 이동 |
| `PgUp` `PgDn` `g` `G` | 쪽 이동 · 처음 · 끝 |
| `/` | 필터 입력. 이름은 대소문자 무시 부분 일치, PID 는 완전 일치. `Enter` 확정, `Esc` 해제 |
| `Esc` | 필터 해제 |
| `s` | 정렬 기준 순환: CPU → 메모리 → PID → 이름. 방향은 기준별 기본값으로 초기화 |
| `r` | 정렬 방향 뒤집기 |
| `a` | 조회 불가 프로세스 표시 전환 |
| `x` | 종료 요청(SIGTERM), 확인 필요 |
| `K` | 강제 종료(SIGKILL), 확인 필요 |
| `z` | 일시 정지(SIGSTOP), 선택을 옮긴 뒤에는 확인 없음 |
| `c` | 재개(SIGCONT), 선택을 옮긴 뒤에는 확인 없음 |
| `?` | 도움말 |
| `q` `Ctrl-C` | 끝내기 |

- 확인 창: `y` 만 승인, 그 밖의 키는 취소
- 도움말: 아무 키나 누르면 닫힘

## 4. 프로세스 제어 규칙

- 선택은 PID 기준 유지
  * 갱신 · 재정렬로 줄 위치가 바뀌어도 같은 프로세스를 가리킴
  * 선택한 프로세스가 사라지면 같은 줄 위치의 프로세스로 이동
- 선택을 옮기기 전 상태
  * 맨 위 줄을 현재 줄로 취급
  * 맨 위 줄은 갱신마다 바뀌므로 모든 동작에 확인 창 표시
  * 동작 키를 누른 시점의 프로세스로 선택 고정
- 제어 요청은 키를 누른 시점의 PID · 시작 시각 · 이름을 함께 보관
- 신호를 보내기 직전에 시작 시각 재확인
  * 다르면 PID 재사용으로 판단, 신호를 보내지 않고 "프로세스가 바뀌었습니다" 표시
- 거부 대상
  * PID 0 · 1
  * salpi 자신
  * 조회 불가 프로세스(시작 시각을 확인할 수 없음)
  * 일시 정지에 한해 salpi 의 조상 프로세스(터미널 · 셸이 멈추면 조작 불가)
- 실패 표시
  * 권한 없음(EPERM): "권한이 없습니다. sudo 로 실행하면 가능합니다"
  * 이미 종료(ESRCH): "이미 종료된 프로세스입니다"
- 성공 표시: "{이름}({PID}) {동작} 완료"

## 5. 자료 구조 · 모듈

- 원칙: 상태마다 소유자 1곳, `sysinfo` · `ratatui` 타입은 경계 모듈 밖으로 노출 금지

```rust
// collect.rs — 시스템 경계. Sampler 가 sysinfo 핸들과 직전 계수를 소유
pub struct Snapshot { pub cpu: Cpu, pub mem: Mem, pub disks: Vec<Disk>, pub disk_io: IoRate, pub net: NetRate, pub procs: Vec<Proc> }
pub struct Cpu { pub total: f32, pub cores: Vec<f32>, pub load: [f64; 3] }
pub struct Mem { pub total: u64, pub used: u64, pub swap_used: u64, pub swap_total: u64, pub pressure: Pressure }
pub enum Pressure { Normal, Warn, Critical, Unknown }
pub struct Disk { pub mount: String, pub total: u64, pub available: u64 }
pub struct IoRate { pub read: u64, pub write: u64 }   // 초당 바이트
pub struct NetRate { pub rx: u64, pub tx: u64 }       // 초당 바이트
pub struct Proc { pub pid: u32, pub name: String, pub readable: Option<ProcDetail> } // None = 조회 불가
pub struct ProcDetail { pub parent: Option<u32>, pub user: String, pub cpu: f32, pub mem: u64, pub state: RunState, pub start_time: u64 }

// app.rs — 순수 로직. 입출력 없음
pub enum Mode { Browse, Filter, Confirm(Request), Help }
pub enum Selection { Top, Pid(u32) }   // Top = 아직 옮기지 않음, 맨 위 줄이 현재 줄
pub struct Request { pub target: Target, pub action: Action }
pub struct Target { pub pid: u32, pub start_time: u64, pub name: String }
pub enum Action { Terminate, Kill, Suspend, Resume }
pub enum Effect { Quit, Apply(Request) }
pub fn update(app: &mut App, key: Key, snap: &Snapshot) -> Option<Effect>;
pub fn rows<'a>(app: &App, snap: &'a Snapshot) -> Vec<&'a Proc>;   // 필터 · 정렬 결과
```

- 구현 반영 사항
  * `Sampler::sample(&mut self, snap: &mut Snapshot)`: 프로세스 목록을 2회마다 갱신하므로 `Snapshot` 을 제자리 갱신
  * 실행 상태 · 시작 시각: `proc_pidinfo(PROC_PIDTBSDINFO)` 값 사용(일시 정지 후에도 `sysinfo` 상태 값은 바뀌지 않음, 실측)
  * 프로세스 메모리: `proc_pid_rusage` 의 `ri_phys_footprint` 사용
- `Proc.readable: Option<_>`: 조회 불가를 0 값과 구분되는 상태 1개로 표현
- `Selection`: 선택을 옮기기 전 상태를 `Top` 으로 표현, `Top` 에서의 동작은 항상 확인
- `Mode`: 화면 상태를 불리언 여러 개 대신 열거형 1개로 표현
- 동작 표 1곳: `Action` 별 키 · 신호 번호 · 표시 이름 · 확인 필요 여부를 상수 표 하나로 관리, 키 처리 · 도움말 · 확인 창이 같은 표 참조
- 모듈
  * `collect`: `Sampler::sample() -> Snapshot`, 메모리 압력 `sysctl` 호출, uid → 사용자 이름 캐시
  * `control`: `apply(&Request) -> Result<(), ControlError>`, 4장 거부 규칙 중 PID · 시작 시각 검사와 신호 전송
  * `app`: `App` 상태, `update`, `rows`
  * `history`: 고정 길이 60 원형 버퍼
  * `format`: 바이트 · 속도 표기
  * `ui`: `draw(frame, &App, &Snapshot, &History)`
  * `main`: 터미널 설정 · 복구(패닉 포함), 입력 대기와 주기 갱신 루프
- 인자: `--interval <ms>`(250 미만은 250 으로 올림), `--help`, `--version`. 인자 해석 크레이트 미사용

## 6. 메모리 예산 · 빌드 설정

- 예산(측정 전 확정): 실행 중 물리 메모리 사용량(phys_footprint) 10 MB 이하
  * 조건: 갱신 1초, 프로세스 약 650개, 터미널 100 × 30
  * 초과 시: 한도를 정하는 원인을 `vmmap --summary` 로 확인한 뒤 수정
- CPU 목표(프로파일 후 확정): 갱신 1초 기준 코어 1개의 1% 이하
- 실측(최종 빌드, 갱신 1초, 프로세스 약 700개, 터미널 100 × 30)
  * 물리 메모리: 5.2 ~ 5.7 MB(실행 3회, 실행마다 5회 측정), 예산 충족
  * CPU: 코어 1개의 1.60%(30초 구간 5회 중앙값, 범위 1.53 ~ 1.67%), 목표 미달
  * 수정 전 CPU: 3.60%(같은 방법, 범위 3.36 ~ 3.86%)
- CPU 목표 미달 원인(프로파일 3회)
  * 볼륨 목록 갱신: 10초마다 37 ~ 53 ms
  * `sysinfo` 프로세스 갱신: 초당 약 4.4 ms, 요청하지 않은 `KERN_PROCARGS2` 조회 포함
- CPU 후속 후보(미착수)
  * 디스크 용량 조회를 표시 볼륨 한정 자체 구현으로 교체
  * 프로세스 조회를 `libproc` 직접 호출로 교체
- 의존성 최소화
  * `sysinfo`: `default-features = false`, 필요한 기능만(`system` · `disk` · `network`)
  * `ratatui`: `default-features = false`, `crossterm` 백엔드만
- 릴리스 프로필: `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`
- 갱신마다 새로 읽는 항목 한정: 프로세스는 CPU · 메모리 · 사용자만(명령줄 · 환경 변수 · 실행 경로 제외)

## 7. 테스트 · 검증

- 단위(순수 로직, 꾸민 `Snapshot` 사용)
  * 키 입력에 따른 `Mode` 전이와 `Effect`
  * 재정렬 · 갱신 후에도 선택이 같은 PID 를 가리키는지
  * 필터 · 정렬 결과, 조회 불가 프로세스 맨 뒤 배치
  * 조회 불가 · PID 1 · 조상 프로세스에 대한 거부
  * 속도 계산, 바이트 표기, 원형 버퍼 길이
- 통합(실제 시스템)
  * 테스트가 직접 띄운 `sleep` 자식 프로세스만 대상
  * 일시 정지 → 상태 확인 → 재개 → 종료 요청 → 종료 확인
  * 시작 시각이 다른 요청은 거부되고 자식 프로세스가 살아 있는지
  * `Sampler` 표본에 자기 PID 가 상세 값과 함께 포함되는지
- 화면: `ratatui` `TestBackend` 100 × 30 · 80 × 24 · 60 × 10 에 그린 결과의 문자열 확인
- 실기: tmux 에서 실제 실행, 화면 캡처, 시험용 `sleep` 프로세스 제어, 메모리 5회 측정
  * 검사 스크립트: `scripts/verify-tui.sh <salpi 경로> <출력 폴더>`
  * 신호 대상: 스크립트가 직접 띄운 `sleep` 프로세스 한정

## 8. 범위 밖 (추가 후보)

- 배터리(잔량 · 충전 상태 · 사이클 · 소비 전력), 온도 · 팬
- 메뉴바 요약 표시
- 임계값 알림(메모리 압력 · 디스크 잔여 · CPU 독점 프로세스)
- 포트 점유 프로세스 조회 · 종료
- 프로세스별 네트워크 사용량, GPU 사용률
- 우선순위 조정(renice), 프로세스 트리 보기, 상세 정보(명령줄 · 경로)
- 기록 저장 · 내보내기, 한 번 출력 모드(JSON)
