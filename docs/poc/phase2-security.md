# Phase 2 보안 자가 점검 (요건서 §6.2 NFR-S1~S6, §10)

- 점검일: 2026-12-11 / 브랜치 `feat/settings-app` (563a6be), 범위 `phase/2-settings..HEAD`
- 대상: `cargo build --release` 결과물 2개와 `crates/*/src`

| exe | 크기 | SHA-256 |
|---|---|---|
| `custom-windows-message.exe` | 341,504 B | `e5674fcf306352b72476c327265e8c785209ac9b138dc1b73ff4046acef02b9d` |
| `custom-windows-message-settings.exe` | 269,312 B | `1e6826156b89ab8421badb6e289e9830a3f9c3cd9027cd9fb6a05a73075c663d` |

- 앱은 실행하지 않았다. 아래는 모두 정적 점검이다.
- 반복 점검: `cargo test -p platform --test security` (5건 통과). 이번 변경에 맞춘 허용 목록은 이미 갱신되어 있어 테스트를 추가하지 않았다.
- `cargo test --workspace` 41건 통과, 0건 실패, 6건 `#[ignore]`. `cargo clippy --workspace --all-targets -- -D warnings -D clippy::undocumented_unsafe_blocks`와 `cargo fmt --check` 통과.

## 요약

두 exe 모두 NFR-S1~S6과 §10 항목에서 위반을 찾지 못했다. `cargo deny`는 미설치라 실행하지 못했고, 실행 중 동작은 확인하지 않았다.

## 점검 결과

| 항목 | 방법 | 결과 |
|---|---|---|
| 네트워크 DLL·API 없음 (S4, §10) | `dumpbin /imports`, `/dependents`, exe 안의 문자열 검색(ASCII·UTF-16) | 통과. 상주: kernel32, ntdll, user32, shell32, dwmapi, advapi32, api-ms-win-shcore-scaling, api-ms-win-core-synch. 설정: kernel32, ntdll, user32, shell32, gdi32, api-ms-win-shcore-scaling, api-ms-win-core-synch. ws2_32·winhttp·wininet 등은 import에도 문자열에도 없다. 지연 로드 없음. URL은 매니페스트 네임스페이스 2개뿐 |
| 금지 crate (S4, §7.2) | `cargo tree --workspace -e normal,build,dev --target all`, `Cargo.lock` | 통과. 외부 crate는 `windows-sys`, `windows-link` 2개 그대로. 추가한 feature는 `Win32_UI_Controls`, `Win32_UI_Input_KeyboardAndMouse` |
| 매니페스트 asInvoker (S3) | `mt.exe -inputresource:<exe>;#1` | 통과. 두 exe 모두 `asInvoker`, `uiAccess="false"`, PerMonitorV2 |
| DLL 로드 보강 | `dumpbin /loadconfig`, `/headers` | 두 exe 모두 Dependent Load Flag = 0x800, ASLR(High Entropy), DEP. 설정 앱은 `build = "../core/build.rs"`로 같은 설정을 쓴다 |
| 주입·저수준 훅 없음 (S1, S2) | 소스 검색, import 확인 | 통과. 설정 앱에는 훅 API가 없다. `SetWinEventHook`은 기존 `win_event.rs`뿐. `SetWindowsHookEx`·`RegisterHotKey` 없음 |
| 다른 프로세스 핸들 (§10) | `OpenProcess`, `Command::` 전수 확인 | 통과. `OpenProcess`는 기존 `window.rs`의 `PROCESS_QUERY_LIMITED_INFORMATION`뿐이고 설정 앱은 import하지 않는다. 새 `CreateProcessW` 용도는 상주 앱의 설정 exe 실행이며 자식 핸들은 바로 닫는다 |
| 쓰기 범위 (S5) | 파일·레지스트리 쓰기 호출 전수 확인 | 통과. 새 쓰기는 설정 앱의 `save` 하나로, 자기 설정 폴더 생성, `config.ini.tmp` 작성, `config.ini`로 rename. 파일에는 검증한 값으로 `to_ini`가 만든 글만 들어간다. 설정 앱은 advapi32를 import하지 않는다(레지스트리 쓰기 없음) |
| 알림 내용 저장·로깅 없음 (S6) | 텍스트를 읽는 API와 출력 경로 검색 | 통과. 아래 `GetDlgItemTextW` 참고. `GetWindowText`·`WM_GETTEXT`·UIAutomation·`println!`·`OutputDebugString` 없음 |
| `unsafe` 위치와 근거 (§10) | 테스트, clippy | 통과. 새 `unsafe`는 `platform/src/form.rs`, `monitor.rs`에만 있고 모두 `// SAFETY:`가 있다. `settings`는 `#![forbid(unsafe_code)]` |

## 새로 import한 API의 용도

| API | 용도 | 판정 |
|---|---|---|
| `GetDpiForMonitor` (두 exe) | 모니터 배율 조회. 설정 앱 미리보기 크기 계산. 상주 앱도 모니터 정보를 같이 쓰므로 import된다 | 읽기 전용 |
| `GetDlgItemTextW` | 설정 창 자신의 Offset X/Y 입력칸 읽기. 대상 폼 핸들은 자기 프로세스가 만든 창, 버퍼 16자 | 다른 앱·알림 텍스트를 읽지 않는다 |
| `SendMessageW`, `GetDlgItem`, `SetWindowTextW` | 자기 컨트롤의 값 읽기·쓰기와 상태 줄 표시 | 자기 창만 |
| `IsDialogMessageW`, `GetMessageW`, `GetFocus`, `SetFocus`, `IsChild` | 설정 창의 메시지 루프와 키보드 이동 | 전역 키 입력을 받지 않는다 |
| `Shell_NotifyIconW` (설정) | "Test notification"의 임시 트레이 아이콘과 고정 문구 알림 | 시스템 설정 변경 없음 |
| `CreateFontW`, `DeleteObject` | 창 글꼴 | 해당 없음 |
| `MoveFileExW` (설정) | `fs::rename`(저장) | 자기 설정 파일만 |

## 참고 (요건 위반 아님)

- 상주 앱의 "Open settings"는 자기 exe 폴더의 `custom-windows-message-settings.exe`를 전체 경로로 실행한다. 검색 경로는 쓰지 않지만 서명을 확인하지 않으므로, 그 폴더에 쓸 수 있는 사람이 같은 이름의 파일을 두면 실행된다(권한 상승은 없음). 두 exe를 전용 폴더에 함께 배포하는 것을 권한다.
- 저장에 실패하면 `config.ini.tmp`가 남는다(`phase2-settings.md`에 기록). 내용은 설정값뿐이다.

## 확인 못 한 것과 수동 확인 절차

| 항목 | 이유 | 절차 |
|---|---|---|
| `cargo deny check` | 미설치 | `cargo install cargo-deny` 후 `cargo deny init`, `cargo deny check` |
| 실행 중 로드되는 DLL | 앱 미실행. 입력칸 때문에 IME DLL이 OS에 의해 올라올 수 있다 | 설정 창에서 입력, Preview, Test, Save 후 Process Explorer의 DLL 목록 확인 |
| 실행 중 네트워크 연결 0 | 앱 미실행 | 두 프로세스 각각 `Get-NetTCPConnection -OwningProcess <pid>`, `Get-NetUDPEndpoint -OwningProcess <pid>`가 비어 있는지 |
| 실행 중 파일·레지스트리 쓰기 | 앱 미실행 | Process Monitor에서 프로세스 이름으로 필터, `WriteFile`·`SetRenameInformationFile`·`RegSetValue` 확인 |
| 관리자 승격 없음 | 앱 미실행 | 작업 관리자 세부 정보의 "권한 상승" 열이 "아니요" |

## 범위 밖

- NFR-S7 코드 서명: 두 exe 모두 `NotSigned`. 배포 전에 필요하다.
