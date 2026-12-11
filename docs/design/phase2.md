# Phase 2 설계 — 설정 앱 (FR-11)

## 범위

| FR | 이번 phase |
|---|---|
| FR-11 설정 앱 (별도 exe, 미리보기, 테스트 알림) | 구현 |
| FR-12 LINE·카카오톡 팝업 이동 | **보류** — 팝업 식별 조건 미확인 (CHECKLIST C-06) |
| FR-13 앱별 규칙 | **보류** — 토스트는 발신 앱 식별 불가, 팝업은 FR-12가 선행 |

## 방식

- 새 crate 없이 Win32 표준 컨트롤. UI 코드(unsafe)는 `platform::form`, 값 변환·검증은 `crates/settings`(forbid unsafe).
- exe 이름 `custom-windows-message-settings.exe`. 상주 exe 옆에 있으면 트레이의 "Open settings"가 이것을 실행하고, 없으면 메모장으로 연다.
- 매니페스트는 core의 `build.rs`를 재사용한다(`build = "../core/build.rs"`).

## 화면

```
[x] Enabled
Position      ( ) ( ) ( )     <- 3x3 라디오 버튼 = 9분할 앵커
              ( ) ( ) ( )
              ( ) ( ) ( )
Offset X [    ]  Offset Y [    ]
Monitor  [ Primary           v ]
status line
[Preview] [Test notification]            [Save] [Close]
```

- Tab 이동, Enter = Save, Esc = Close (`IsDialogMessageW`). 입력칸 앞에는 라벨을 둔다.
- DPI: 컨트롤 좌표는 96 DPI 기준 표 하나. 생성 시와 `WM_DPICHANGED`에서 창 DPI로 다시 배치한다.

## 인터페이스

```rust
// platform::form
pub struct FormValues { pub enabled: bool, pub anchor: usize /* 0..9, row-major */, pub offset_x: String, pub offset_y: String, pub monitor: usize /* index into labels */ }
pub enum FormAction { Save, Preview, TestNotification }
pub enum FormReply { Status(String), Preview(Rect), Notify { title: String, text: String } }
pub fn run_form(title: &str, monitor_labels: &[String], initial: FormValues, status: &str,
                handler: impl FnMut(FormAction, &FormValues) -> FormReply + 'static) -> std::io::Result<()>;
```

- `Preview(rect)`: 테두리 있는 최상위·비활성화 창을 그 rect에 띄운다. 클릭하면 닫히고, 다시 누르면 교체된다. 타이머 없음.
- `Notify`: 임시 트레이 아이콘의 풍선 알림(기존 `Tray` 재사용). 상주 앱이 켜져 있으면 설정 위치로 옮겨진다.
- `Monitor`에 `dpi: u32`를 추가한다. 미리보기 크기 = 396x152 × dpi/96 (PoC에서 측정한 토스트 크기).

```rust
// config (순수 + std 파일 경로)
pub fn to_ini(config: &Config) -> String;                    // parse(to_ini(c)) == Ok(c)
pub fn locate(exe_dir: &Path, appdata: Option<&Path>) -> PathBuf;  // core와 설정 앱이 같은 규칙 사용
pub fn mode_arg(exe_dir: &Path, path: &Path) -> &'static str;     // core가 설정 앱에 넘기는 --portable / --appdata
pub fn locate_for(arg: Option<&OsStr>, exe_dir: &Path, appdata: Option<&Path>) -> PathBuf; // 설정 앱
pub fn update_ini(existing: &str, config: &Config) -> String;      // 주석을 유지하고 값만 교체
```

## 저장

- 검증은 `config::parse`를 그대로 쓴다(화면 값으로 INI를 만들어 파싱). 오류는 status line에 표시.
- `config.ini.tmp`에 쓰고 `rename`으로 교체 → 상주 앱이 반쯤 쓴 파일을 읽지 않는다.
- 기존 파일이 파싱되면 `config::update_ini`로 값만 바꾼다(주석·줄 순서 유지, 없는 key는 끝에 추가). 파일이 없거나 파싱에 실패하면 `to_ini` (CHECKLIST C-17).
- 설정 앱 시작 시 파일에 오류가 있으면 기본값을 보여 주고 status line에 알린다. Save를 눌러야 덮어쓴다.
