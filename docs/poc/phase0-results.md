# Phase 0 PoC 결과

- 측정일: 2026-12-11 / OS: Windows 11 Pro, 빌드 26300
- 모니터: 주 2560x1440(작업 영역 높이 1392), 보조 1920x1080(왼쪽, 음수 좌표). 알림 표시 시간 설정 5초
- 도구: `crates/platform/examples/poc_probe.rs`, `scripts/send-toast.ps1`
- 좌표는 `GetWindowRect` 값이다. **화면을 눈으로 확인한 것은 아니다.**

## 확인한 것

### 1. 토스트 창 식별 (§8-1)

| 항목 | 값 |
|---|---|
| 클래스 | `Windows.UI.Core.CoreWindow` |
| 소유 프로세스 | `ShellExperienceHost.exe` |
| style / exstyle | `0x94000000` / `0x00200008` |
| 크기 | 폭 396, 높이 0 → 152 (애니메이션) |
| 기본 위치 | 주 모니터 작업 영역 아래쪽. x는 2종 관찰: `2164`(오른쪽 끝), `2096`(빠른 설정을 연 뒤부터, 원인 미확인). **기본 위치를 하드코딩하지 않는다** |

**함정**: 알림 센터도 클래스·프로세스·style·exstyle이 같다. 알림 센터는 `(2200,0)-(2560,1392)`로 작업 영역 높이 전체를 차지한다.
→ 판정 조건: 클래스 + exe + **창 높이 < 작업 영역 높이**. 빠른 설정은 `ShellHost.exe`의 `ControlCenterWindow`라서 클래스에서 걸러진다.

### 2. 가장 이른 WinEvent (§8-2)

- 창이 **재사용**되므로 `CREATE`/`SHOW`는 오지 않는다.
- `EVENT_OBJECT_UNCLOAKED`가 가장 먼저 온다(첫 `LOCATIONCHANGE`보다 0~125ms 앞).
- 숨길 때는 `EVENT_OBJECT_CLOAKED`. `IsWindowVisible`은 숨겨진 상태에서도 true이므로 쓸 수 없다. `DWMWA_CLOAKED`로 판정한다.

### 3. 다른 프로세스 창 이동 (§8-3)

- `SetWindowPos`는 관리자 권한 없이 성공한다. 음수 좌표(보조 모니터)도 된다.
- 셸은 `UNCLOAKED`의 약 105~125ms 뒤에 **한 번** 기본 위치로 되돌린다. 다시 옮기면 숨을 때까지 유지된다.
- 되돌림 이벤트 수신부터 재이동 완료까지 약 1ms.
- 따라서 `UNCLOAKED`와 `LOCATIONCHANGE` 둘 다에 반응해야 한다.

### 4. 깜빡임 (§8-4) — 부분 확인

- 되돌림 4회 중 3회는 창 높이 0, 1회는 높이 43인 상태로 기본 위치에 있다가 옮겨졌다.
- rect는 콜백 시점 값이므로 좌표만으로는 판단할 수 없다. **깜빡임 여부는 미확인, 육안 확인 필요** (CHECKLIST C-03).

### 5. 여러 토스트 (§8-5)

- 텍스트 토스트 3개를 연속으로 한 번 보낸 결과: 창은 1개, 높이는 152를 넘지 않았고 약 20초 뒤 cloak됐다(순차 표시로 추정, 육안 확인 아님).
- 다음 토스트로 넘어갈 때 최상위 창 이벤트는 없다.
- → 이 조건에서는 창을 옮기면 OS의 표시를 그대로 따라간다. Phase 1은 별도 배치 코드 없이 시작하고, 큰 토스트·긴 스택을 확인한 뒤 FR-06 완료를 판정한다 (CHECKLIST C-04).

### 6. 발신 앱 식별 (§8-6, FR-13)

- 발신 앱은 PowerShell AppId 하나로만 확인했다. 토스트 창이 앱과 무관하게 셸 소유 창 하나라면 **창 속성만으로는 발신 앱을 알 수 없다.**
- 알아내려면 UI Automation 등으로 토스트 내용을 읽어야 하는데, 방식 A의 "내용을 읽지 않는다"(§4)와 충돌한다. → **방식 A에서 토스트의 앱별 규칙은 불가능하다고 판단.** LINE·카카오톡이 자체 팝업 창을 쓴다면 프로세스로 구분할 수 있겠지만 팝업은 확인하지 못했다.

### 8. `UserNotificationListener` (§8-8) — 부분 확인

- 비패키지 프로세스(Windows PowerShell 5.1)에서 `UserNotificationListener.Current.GetAccessStatus()` = `Allowed`.
- 같은 객체의 `add_NotificationChanged(...)`는 `Exception from HRESULT: 0x80070490 (Element not found)`로 실패. 알림 내용은 읽지 않았다.
- 폴링이 금지이므로, **모듈 B는 패키지 ID(sparse package 등)가 필요할 가능성이 높다.** Rust exe와 패키지 ID를 부여한 상태에서의 재확인이 필요하다.

### 9. 리소스 베이스라인 (§8-9)

[phase0-baseline.md](phase0-baseline.md) 참고.

## 확인하지 못한 것

| 항목 | 이유 |
|---|---|
| LINE·카카오톡 팝업 식별 조건 (§8-7) | 두 앱 모두 알림 팝업을 발생시키지 못함(실제 메시지 수신 필요). 평상시 창 클래스: 카카오톡 `EVA_Window_Dblclk`/`EVA_Window`, LINE `Qt663QWindowIcon` 등 Qt 계열 |
| 다른 발신 앱의 토스트 | PowerShell AppId만 사용 |
| 깜빡임 육안 확인 | 사용자 부재 |
| 배율이 서로 다른 모니터 | 현재 구성의 배율 차이를 만들 수 없음(시스템 설정 변경 금지) |
| 버튼·이미지가 있는 큰 토스트, 긴 스택 | 테스트 스크립트는 텍스트 토스트만 보냄 |
| 표시 언어 ko/ja/en 비교 | 현재 언어만 확인. 판정 조건은 언어 비의존 속성만 사용 |

## Phase 1에 넘기는 설계 결론

1. 전역 훅은 `CLOAKED`/`UNCLOAKED`만. `LOCATIONCHANGE`를 전역으로 걸면 마우스 커서·캐럿 이동마다 깨어난다.
2. 위치 훅은 토스트가 보이는 동안 그 프로세스·스레드에만 건다.
3. cloak 상태의 창은 옮기지 않는다. 표시 주기당 이동 횟수에 상한을 둔다.
