# Phase 1 설계 — 코어 MVP

근거: `docs/poc/phase0-results.md`. 요건서 §7.1의 crate 구성을 따른다. 새 crate 없음.

## 1. PoC에서 정해진 것

- 토스트 창은 **재사용**된다. `CREATE`/`SHOW`가 오지 않고, 표시 여부는 cloak 상태로만 구분된다.
- 순서: `UNCLOAKED` → (약 110ms 뒤) 셸이 기본 위치로 한 번 되돌림(`LOCATIONCHANGE`) → 높이 0→152 애니메이션 → `CLOAKED`.
- 알림 센터는 토스트와 클래스·프로세스·style이 같다. 다른 점은 높이가 작업 영역 전체라는 것.
- 연속 토스트는 창 하나에서 처리된다. 창을 옮기면 OS의 스택 배치를 그대로 따라간다.

## 2. crate별 책임

### placement (순수 로직, 의존 없음)

```rust
pub struct Point { pub x: i32, pub y: i32 }
pub struct Size  { pub width: i32, pub height: i32 }
pub struct Rect  { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }  // width(), height(), size()
pub enum Anchor  { TopLeft, TopCenter, TopRight, MiddleLeft, MiddleCenter, MiddleRight, BottomLeft, BottomCenter, BottomRight }
pub fn place(work_area: Rect, window: Size, anchor: Anchor, offset: Point) -> Point
```

- 오프셋은 **화면 좌표 방향**(x+ 오른쪽, y+ 아래), 물리 픽셀. 앵커에 따라 부호가 바뀌지 않는다.
- 결과는 창이 작업 영역 안에 들어오도록 clamp. 창이 작업 영역보다 크면 왼쪽·위를 맞춘다.
- 오버플로 없이 계산한다(i64 또는 saturating). 어떤 i32 입력에도 패닉 금지.

```rust
pub struct Monitor { pub work_area: Rect, pub number: u32, pub primary: bool }  // number: \\.\DISPLAYn 의 n
pub enum Target { Primary, Index(usize), Number(u32) }
```
모니터 선택은 core에서 한다(커서·포그라운드는 OS 정보). placement에는 `Monitor`를 두지 않아도 되면 두지 않는다 — platform이 정의한다.

### config (순수 로직, 의존 없음)

형식: **INI 스타일 `key = value`**, 직접 파싱 (D-03 임시 결정).

```ini
# custom-windows-message settings
enabled = true
anchor = top-center        # top|middle|bottom - left|center|right
offset_x = 0               # -10000..=10000, 물리 픽셀
offset_y = 24
monitor = primary          # primary | cursor | foreground | 1..=64 (DISPLAYn)
```

```rust
pub struct Config { pub enabled: bool, pub anchor: Anchor, pub offset_x: i32, pub offset_y: i32, pub monitor: MonitorMode }
pub enum Anchor { ...9개 }   // config는 placement에 의존하지 않는다(§7.1). core가 변환
pub enum MonitorMode { Primary, Cursor, Foreground, Number(u32) }
pub fn parse(text: &str) -> Result<Config, ParseError>   // ParseError { line: usize, kind }
impl Default for Config   // enabled, top-center, (0,24), primary
pub const DEFAULT_FILE: &str   // 주석 달린 기본 설정 파일 내용. parse(DEFAULT_FILE) == Default
```
- UTF-8 BOM 허용, CRLF 허용, 빈 줄·`#`·`;` 주석 허용(줄 끝 주석 포함). 키·값 대소문자 무시.
- 누락 키는 기본값. 모르는 키·잘못된 값·`=` 없는 줄은 오류(오타를 알려야 한다). 같은 키 반복은 마지막 값.

### platform (unsafe는 여기에만)

| 모듈 | 내용 |
|---|---|
| `constants` | 토스트 클래스명, 소유 exe 이름 |
| `os_version` | `RtlGetVersion` → build. `is_supported()` = build >= 22000 |
| `toast_locator` | `trait ToastLocator { fn is_toast(&self, w: &WindowInfo) -> bool }`, `win11.rs` |
| `window` | `query(hwnd) -> Option<WindowInfo{class, exe, rect, work_area, cloaked, pid, tid}>`, `move_to(hwnd, Point)` (`SWP_NOSIZE|NOZORDER|NOACTIVATE|ASYNCWINDOWPOS`) |
| `monitor` | 모니터 목록, 커서·포그라운드 창의 모니터 |
| `win_event` | RAII 훅. out-of-context + skip own process |
| `tray` | 아이콘, 메뉴, 풍선 알림(테스트 알림 겸용), `TaskbarCreated` 재등록 |
| `autostart` | HKCU Run 읽기·쓰기·삭제 |
| `shell` | 단일 인스턴스 mutex, 설정 파일 열기(`%SystemRoot%\System32\notepad.exe`) |
| `app_loop` | 숨은 창 + `MsgWaitForMultipleObjectsEx(INFINITE)` + 설정 폴더 변경 핸들(`FindFirstChangeNotificationW`) |

`WindowInfo`는 순수 데이터이므로 `is_toast`는 단위 테스트가 가능하다.

**Win11 판정**: `class == Windows.UI.Core.CoreWindow` && `exe == ShellExperienceHost.exe`(대소문자 무시) && `rect.height() < work_area.height()`.

**훅 전략 (NFR-P1의 핵심)**
- 전역 훅: `EVENT_OBJECT_CLOAKED..=UNCLOAKED` 만. 마우스·캐럿 이동으로 깨어나지 않는다.
- 토스트가 UNCLOAKED 되면 **그 창의 pid/tid에만** `EVENT_OBJECT_LOCATIONCHANGE` 훅을 걸고, CLOAKED 되면 해제한다.
- 타이머·폴링 없음.

**재진입**: `TrackPopupMenu`는 안에서 메시지 루프를 돌려 WinEvent가 끼어든다. 상태를 빌린 채 메뉴를 띄우지 않는다. `thread_local` + `RefCell::try_borrow_mut`(실패하면 그 이벤트만 버림). 패닉 경로 금지.

### core (`custom-windows-message`, forbid unsafe)

- 시작: 단일 인스턴스 확인 → OS 확인 → 설정 로드 → 트레이 → 훅 → 루프.
- 설정 위치: exe 옆에 `config.ini`가 있으면 그것(포터블), 없으면 `%APPDATA%\custom-windows-message\config.ini`(없으면 기본 파일 생성).
- 설정 변경 이벤트 → 다시 읽기. 파싱 오류면 **직전 설정 유지** + 트레이 풍선으로 줄 번호 알림.
- 토스트 처리
  - `UNCLOAKED`: `is_toast`면 세션 시작 {hwnd, 대상 모니터(이 시점에 한 번 결정), 이동 횟수 0}, 위치 훅 설치, 이동.
  - `LOCATIONCHANGE`: 세션 hwnd이고 cloak 아님 → 목표 좌표 계산 → 현재와 다를 때만 이동.
  - `CLOAKED`: 세션 종료, 위치 훅 해제.
  - 한 세션의 이동은 최대 32회(다른 도구와의 무한 줄다리기 방지).
- 대상 모니터를 못 찾으면 주 모니터.
- 트레이 메뉴: Pause/Resume, Open settings, Send test notification, Start with Windows(체크), Exit.

## 3. 요건 대응

| FR | 대응 |
|---|---|
| 01 | win_event + 위 훅 전략 |
| 02 | placement |
| 03 | monitor + config.monitor |
| 04 | 모니터 정보를 캐시하지 않으므로 별도 재계산이 필요 없다 |
| 05 | 매니페스트 PerMonitorV2 |
| 06 | Win11은 OS가 창 안에서 쌓는다. 별도 코드 없음 |
| 07 | tray |
| 08 | config + app_loop 폴더 감시 |
| 09 | autostart (메뉴 체크, 기본 OFF) |
| 10 | crt-static + 포터블 설정 경로 |

## 4. 작업 순서

1. `feat/placement` → test-agent-1
2. `feat/config` → test-agent-2
3. `feat/platform` → test-agent-3
4. `feat/core-app` → test-agent-4(리소스), test-agent-5(보안)
