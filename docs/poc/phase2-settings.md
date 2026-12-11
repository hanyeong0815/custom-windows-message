# Phase 2: 설정 앱과 상주 앱 연동 확인 (FR-11)

- 측정일: 2026-12-11 (1회)
- 환경: Windows 11 Pro 10.0.26300. DISPLAY1 2560x1440(주, 작업 영역 `(0,0,2560,1392)`), DISPLAY2 1920x1080(작업 영역 `(-1920,0,0,1032)`), 둘 다 96 DPI
- 대상: 커밋 `563a6be`의 `cargo build --release` 결과물

## 방법

- 빈 전용 폴더에 두 exe와 `config.ini`를 두고 포터블 모드로 실행했다. `%APPDATA%`, 자동 시작은 건드리지 않았다.
- PowerShell에서 설정 창 컨트롤에 메시지를 보내 조작했다. 컨트롤 ID는 `platform/src/form.rs`의 상수다.
  - Save=`WM_COMMAND 1`, Close=2, Preview=3, Test=4, 앵커=10..18(`BM_SETCHECK`), 오프셋=6·7(`WM_SETTEXT`), 모니터=8(`CB_SETCURSEL`)
  - Enter·Esc는 입력칸에 `WM_KEYDOWN`을 post해 `IsDialogMessageW` 경로를 탔다.
- 토스트 위치는 `target\release\examples\poc_probe.exe`(`--move` 없음) 로그의 마지막 표시 중 rect다.
- 기대 좌표는 코드와 별도로 "작업 영역의 앵커 칸 + 오프셋, 작업 영역 안으로 제한"을 스크립트에서 다시 계산했다.

자동 테스트(`#[ignore]`)는 추가하지 않았다. 설정 창을 밖에서 조작하려면 `windows-sys`가 필요한데 `crates/settings`에는 그 의존이 없고, 새 dev-dependency는 넣지 않기로 했다.

## 확인한 것

### 저장 → 상주 앱 반영 (재시작 없음, 같은 PID)

| 조작 | 설정 앱의 Test notification 토스트 rect | 판정 |
|---|---|---|
| 시작 값 top-center, 0,24, Primary | `(1082,24,1478,177)` | 일치 |
| Save: top-left, 40,60, Primary | `(40,60,436,213)` | 일치 |
| Save: bottom-right, -10,-20, Display 2 | `(-406,859,-10,1012)` | 일치 (음수 좌표) |
| Save: Enabled 해제 | `(2096,1239,2492,1392)` (OS 기본 위치) | 이동 안 함 |
| Enter 키로 저장: middle-center, 0,0 | `(1082,619,1478,772)` | 일치 |
| Offset X = `abc` 저장 | 직전 위치 유지, 파일 불변, status에 오류 | 정상 |

성공한 저장 뒤에는 매번 `config.ini.tmp`가 남지 않았다.

### 미리보기

- Primary / Display 1 / Display 2 × 앵커 9개 × 오프셋 4종(`0,0`, `15,-25`, `10000,-10000`, `-10000,10000`) = **108건 모두 기대 rect와 일치**. Display 2 예: top-left `(-1920,0,-1524,152)`, bottom-right `(-396,880,0,1032)`.
- Mouse cursor 모드: 커서가 있던 DISPLAY1에 표시(1건).
- 확장 스타일 `0x08000088`(topmost, noactivate, toolwindow). 미리보기를 띄워도 포그라운드 창이 바뀌지 않았다.
- 클릭(`WM_LBUTTONUP`)하면 숨고, 다시 누르면 다시 보인다.

### 단일 인스턴스와 종료

- 두 번째 설정 앱은 바로 종료(종료 코드 0, 측정 7ms)하고 첫 번째는 유지된다.
- Esc, Close 버튼(미리보기와 임시 트레이 아이콘이 있는 상태), `WM_CLOSE` 모두 종료 코드 0. 끝난 뒤 남은 프로세스와 `.tmp` 없음.
- 오류가 있는 파일로 시작하면 기본값과 오류 문구를 보여 주고, Save 없이 닫으면 파일은 그대로다.

### 핸들 해제 (설정 앱)

| 시점 | 핸들 | GDI | USER | Private Bytes |
|---|---|---|---|---|
| Preview+Save 5회 후 | 124 | 16 | 36 | 1,925,120 |
| Preview+Save 205회 후 | 124 | 16 | 36 | 1,925,120 |
| Test notification 1회 후 | 155 | 16 | 36 | 2,121,728 |
| Test notification 11회 후 | 155 | 16 | 36 | 2,121,728 |

반복에 따른 증가는 없다. 첫 알림에서 늘어난 것은 한 번뿐이다.

## 발견한 문제

**저장에 실패하면 `config.ini.tmp`가 남는다** (경미). `crates/settings/src/main.rs`의 `save`는 `rename`이 실패해도 임시 파일을 지우지 않는다.

재현:

1. `config.ini`에 읽기 전용 속성을 주거나, 다른 프로그램이 삭제 공유 없이 연 상태로 둔다.
2. 설정 앱에서 Save를 누른다.
3. status에 `Not saved: ... (os error 5)`가 뜨고, `config.ini`는 그대로이며 `config.ini.tmp`가 남는다.

다음 저장이 성공하면 사라진다. 상주 앱의 동작에는 영향이 없다.

## 측정값

### 상주 앱 (설정 앱과 함께)

| 시점 | Private Bytes | Working Set | 핸들 | 스레드 |
|---|---|---|---|---|
| 시작 8초 후 | 1,572,864 (1.50 MiB) | 10,448,896 | 134 | 4 |
| 토스트·저장 반복 중 | 1,478,656 ~ 1,576,960 | 10,461,184 ~ 10,518,528 | 134 | 1~4 |
| 설정 앱 종료 30초 후 | **1,482,752 (1.41 MiB)** | 10,465,280 | 134 | 1 |

Phase 1의 유휴값 1.41 MiB와 같다.

### exe 크기

| 파일 | 크기 |
|---|---|
| `custom-windows-message.exe` | 341,504 B (Phase 1: 340,480 B, +1,024 B) |
| `custom-windows-message-settings.exe` | 269,312 B |

### 참고

실제 풍선 토스트의 높이는 153px였고 미리보기는 152px다(`TOAST_SIZE_96DPI`). 아래쪽·가운데 앵커에서 1px 안팎의 차이가 날 수 있다.

## 확인 못 한 것

| # | 항목 | 수동 확인 절차 | 기대 결과 |
|---|---|---|---|
| S-1 | 트레이 "Open settings" | 상주 앱 트레이 메뉴에서 선택. 설정 exe를 지우고 다시 선택 | 설정 앱 실행. 없으면 메모장 |
| S-2 | 실제 키보드 조작 | Tab, 방향키, Alt+E/X/Y/M/P/T/S, Enter, Esc. 다른 창에 갔다가 복귀 | 순서대로 이동, 복귀 시 직전 컨트롤에 포커스 |
| S-3 | 실제 마우스로 미리보기 클릭 | Preview 후 클릭 | 닫힘 |
| S-4 | 96 DPI가 아닌 배율과 `WM_DPICHANGED` | 보조 모니터 배율을 150%로 두고(사용자가 직접) 설정 창을 옮긴 뒤 Preview, Test | 컨트롤이 다시 배치되고 미리보기가 594x228, 위치 일치 |
| S-5 | Foreground window 모드 | DISPLAY2의 창을 활성화한 상태에서 토스트 발생 | DISPLAY2에 표시. 설정 앱의 Preview는 설정 창이 있는 모니터에 표시 |
| S-6 | 화면 낭독기 | 내레이터로 위치 라디오 버튼 이동 | "Top left" 등으로 읽힘 |

설정 창 모양은 `PrintWindow` 캡처 1장(96 DPI, 오류 문구 2줄)으로만 확인했고 잘림은 없었다.

## 추가 확인 (2026-12-12): `--portable` 인자와 주석 유지

release exe 2개와 주석이 든 CRLF `config.ini`를 빈 폴더에 두고 설정 앱을 `--portable`로 실행했다. Offset X를 `42`로 바꾸고 Save 버튼에 `BM_CLICK`을 보냈다.

- 파일은 `offset_x` 값만 바뀐 것과 정확히 일치했다(머리 주석, 줄 끝 `#`·`;` 주석, 마지막 주석, CRLF 유지).
- `config.ini.tmp` 없음, `WM_CLOSE`로 정상 종료, `%APPDATA%\custom-windows-message`는 전후 모두 없음.
- 한계: exe 옆에 `config.ini`가 있으면 인자 없이도 같은 파일을 쓰므로, 이 실험은 `--portable`의 효과를 구분하지 못한다. 확인한 것은 "`--portable`을 줘도 깨지지 않고 주석이 유지된다"까지다.
- `--appdata`는 `%APPDATA%`에 쓰게 되므로 실행하지 않았다(**미확인**).

## 추가 확인 (2026-12-12): 두 번째 실행이 기존 창을 앞으로 가져오는지

대상은 브랜치 `feat/focus-settings`의 미커밋 변경(`focus_form`)을 포함한 release 설정 exe다. 포터블 폴더(빈 `config.ini`)에서 첫 창을 `ShowWindow(SW_MINIMIZE)`로 최소화한 뒤 두 번째를 실행했다.

**계획은 3회였으나 1회만 실행했다.** 2회차 직전 입력 유휴가 750ms(기준 60초)라 중단했다.

| 항목 | 결과 (1회) |
|---|---|
| 두 번째 인스턴스 | 종료 코드 0, 18ms. 첫 번째는 유지 |
| 첫 창 `IsIconic` | 실행 전 true → 후 false (보임) |
| `GetForegroundWindow` | 실행 전 다른 프로세스의 창 → 후 첫 설정 창 |
| `WM_CLOSE` | 첫 번째 종료 코드 0 |

확인 못 한 것:

- 반복 실행 시에도 같은지.
- 사용자가 다른 창에서 작업 중일 때의 전면 전환. 이번 측정은 약 23분 유휴 상태에서 스크립트가 실행한 것이라, 거부되는 경우(작업 표시줄 깜박임)는 보지 못했다.
- 탐색기나 트레이 "Open settings"로 두 번째를 여는 실제 경로.
- 최소화하지 않고 다른 창에 가려진 상태.

수동 절차: 설정 창을 연 뒤 (a) 최소화, (b) 다른 창으로 가리기 각각에서 트레이 "Open settings"를 선택한다. 기대 결과는 창이 하나인 채 복원되어 앞에 오는 것이다.

자동 테스트는 추가하지 않았다. 확인할 동작은 두 프로세스에 걸친 `crates/settings`의 호출 경로인데 `platform` 테스트는 그 경로를 타지 못한다. 전면 전환은 Windows가 거부할 수 있어 단언할 수 없고, `focus_form`은 클래스명만으로 찾으므로 사용자가 열어 둔 실제 설정 창을 건드릴 수 있다.
