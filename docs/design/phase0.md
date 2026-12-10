# Phase 0 설계 — PoC 탐침

목적: 요건서 §8 체크리스트를 실기기에서 확인한다. 제품 코드가 아니라 **측정 도구**를 만든다.

## 산출물

| 파일 | 역할 |
|---|---|
| `crates/platform/examples/poc_probe.rs` | 탐침 exe. WinEvent 관찰, 선택적으로 창 이동, 선택적으로 트레이 아이콘 |
| `scripts/send-toast.ps1` | 테스트 토스트 발생 (Windows PowerShell 5.1, WinRT) |
| `docs/poc/phase0-results.md` | 확인한 것 / 확인 못 한 것 / 측정값 |

## 탐침 동작

- `SetWinEventHook(EVENT_OBJECT_CREATE..=EVENT_OBJECT_LOCATIONCHANGE, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`
- 두 번째 훅 `EVENT_OBJECT_CLOAKED..=EVENT_OBJECT_UNCLOAKED` (같은 플래그). 첫 범위 밖이라 따로 등록한다
- 최상위 창의 `OBJID_WINDOW` 이벤트만 출력: 경과 ms, 이벤트 종류, hwnd, 클래스명, 소유 exe 파일명, style, exstyle, rect, 모니터, visible/cloaked
- **창 제목·내용은 읽지 않는다** (NFR-S6, NFR-C2)
- 인자
  - `--seconds N` : N초 후 종료 (기본 30)
  - `--move x,y` : 토스트 후보를 x,y로 `SetWindowPos`, 이후 rect 변화를 계속 출력
    - 후보: 클래스 `Windows.UI.Core.CoreWindow` + `ShellExperienceHost.exe` + cloaked=0(조회 성공) + 창 높이 < 해당 모니터 작업 영역 높이
    - 높이 조건은 알림 센터 제외용. 알림 센터는 클래스·exe·style·exstyle이 토스트와 같고 작업 영역 높이 전체를 차지한다 (실기기 확인). 그 밖의 셸 UI(빠른 설정 등)가 걸리는지는 미확인
    - 토스트 창은 재사용되고 uncloak 약 110ms 뒤 셸이 기본 위치로 되돌리므로, UNCLOAKED마다 이동 횟수를 초기화하고 표시 주기당 최대 3회까지 이동한다 (OS가 계속 되돌리면 핑퐁 대신 포기)
  - `--tray` : 트레이 아이콘 추가 (리소스 베이스라인용)
- 측정 한계
  - 출력 상태(rect, cloaked 등)는 이벤트 발생 시점이 아니라 콜백 실행 시점 값이다. 조회 실패는 `?`
  - `SetWindowPos` 중 콜백이 재진입하므로 MOVE 줄보다 그로 인한 이벤트 줄이 먼저 찍힐 수 있다
  - 이벤트마다 `OpenProcess`·flush를 하므로 리소스 베이스라인은 화면 조작이 없을 때 잰다
- 다른 프로세스 핸들은 `PROCESS_QUERY_LIMITED_INFORMATION`으로만 연다 (읽기 전용)
- 종료용 `SetTimer` 1회는 감시용이 아니므로 허용. `--seconds 0`이면 타이머 없이 무한 대기 (유휴 측정용)

## 하지 않는 것

- 판정 로직의 일반화(`ToastLocator`)는 Phase 1에서 PoC 결과를 보고 설계한다.
- 설정, 좌표 계산 없음.
