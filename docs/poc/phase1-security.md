# Phase 1 보안 자가 점검 (요건서 §6.2 NFR-S1~S6, §10)

- 점검일: 2026-12-11 / 브랜치 `feat/core-app` (9aec3b6)
- 대상: `target/release/custom-windows-message.exe` (340,480 B, SHA-256 `41534edc29681236e083b51df5c3017c111576b687df1fdb10a11c602117aa19`)와 `crates/*/src`
- 앱은 실행하지 않았다(리소스 측정과 겹침). 아래는 모두 정적 점검이다.
- 반복 점검: `cargo test -p platform --test security` (`crates/platform/tests/security.rs`, 5건)

## 요약

NFR-S1~S6과 §10 항목에서 위반을 찾지 못했다. `cargo deny`는 실행하지 못했고, 실행 중 동작은 확인하지 않았다.
요건 위반은 아니지만 DLL 심기(side-loading) 보강 권고가 1건 있었고, 점검 후 반영했다.

## 점검 결과

| 항목 | 방법 | 결과 |
|---|---|---|
| 네트워크 DLL·API 없음 (S4, §10) | `dumpbin /imports`, `/dependents`, exe 안의 DLL 이름 문자열 검색(ASCII·UTF-16) | 통과. 정적 import는 kernel32, ntdll, user32, shell32, dwmapi, advapi32, api-ms-win-core-synch-l1-2-0. ws2_32·winhttp·wininet 등은 import에도 문자열에도 없다. 지연 로드 import 없음. URL 문자열은 매니페스트 XML 네임스페이스 2개뿐 |
| 금지 crate (S4, §7.2) | `cargo tree --workspace -e normal,build,dev --target all`, `Cargo.lock` | 통과. 외부 crate는 `windows-sys`, `windows-link` 2개. async 런타임·HTTP·소켓 없음. `Win32_Networking*` feature 없음 |
| 매니페스트 asInvoker (S3) | `mt.exe -inputresource:<exe>;#1`로 exe에서 추출 | 통과. `asInvoker`, `uiAccess="false"`, PerMonitorV2가 실제로 임베드됨. 서비스·드라이버 API import 없음 |
| 주입 없음 (S1) | 소스 검색, import 확인 | 통과. `SetWinEventHook`은 `win_event.rs` 한 곳, `hmod = null`, `WINEVENT_OUTOFCONTEXT`. `SetWindowsHookEx`, `CreateRemoteThread`, `WriteProcessMemory`, `VirtualAllocEx` 없음 |
| 저수준 훅 없음 (S2) | 소스 검색, import 확인 | 통과. `WH_KEYBOARD_LL`·`WH_MOUSE_LL` 없음. 단축키 기능 자체가 없음 |
| 다른 프로세스 핸들 (§10) | `OpenProcess` 호출 전수 확인 | 통과. `window.rs` 한 곳, `PROCESS_QUERY_LIMITED_INFORMATION`만, Drop으로 닫음. 참고: 메모장 실행(`CreateProcessW`)이 돌려주는 자식 핸들은 OS 설계상 전체 권한이지만 바로 닫고 아무것도 하지 않는다 |
| 쓰기 범위 (S5) | 파일·레지스트리 쓰기 호출 전수 확인 | 통과. 파일 쓰기는 `settings::create_default`(자기 `config.ini`와 그 폴더, 기존 파일은 덮어쓰지 않음)뿐. 레지스트리 쓰기는 `autostart.rs`의 HKCU Run 값 하나뿐이며 트레이 메뉴를 눌렀을 때만 호출. `SystemParametersInfo` 없음 |
| 알림 내용 저장·로깅 없음 (S6) | 텍스트를 읽는 API와 출력 경로 검색 | 통과. `GetWindowText`·`WM_GETTEXT`·UIAutomation·`UserNotificationListener` 없음. 창에서 읽는 문자열은 클래스명과 소유 exe 파일명뿐이고 메모리에서 판정에만 쓴다. 로그 파일·`println!`·`OutputDebugString` 없음. 풍선 알림에 넣는 글은 자기 문구와 설정 파일 오류 메시지 |
| `unsafe` 위치와 근거 (§10) | `#![forbid(unsafe_code)]` 확인, 테스트, `cargo clippy --workspace --all-targets -- -D clippy::undocumented_unsafe_blocks` | 통과. `unsafe`는 `platform`에만 있고 모든 블록에 `// SAFETY:`가 있다 |
| 메모장 실행 경로 | 코드 확인 | 통과. `GetSystemDirectoryW`의 전체 경로를 쓰므로 검색 경로에 심은 `notepad.exe`는 실행되지 않는다 |
| 바이너리 완화 기능 (참고) | `dumpbin /headers`, `/loadconfig` | ASLR(High Entropy), DEP 켜짐. Dependent Load Flag = 0x800 (아래 보강 반영 후 재확인. 점검 대상 9aec3b6 exe는 0이었다) |

테스트가 실제로 실패하는지는 임시 복사본에서 `// SAFETY:` 삭제, `println!` 추가, `OpenProcess` 권한 변경을 넣어 확인했다(3건 모두 실패 처리됨).

## 보강 (요건 위반 아님, 반영됨)

**exe 폴더의 가짜 `dwmapi.dll`이 로드될 수 있었다.**
`dwmapi.dll`은 KnownDLLs에 없고 Dependent Load Flag가 0이라, Windows는 exe가 있는 폴더를 System32보다 먼저 찾는다.
포터블 실행(FR-10)이라 exe가 다운로드 폴더처럼 누구나 파일을 넣을 수 있는 곳에 놓일 수 있다.
`crates/core/build.rs`에 `/DEPENDENTLOADFLAG:0x800`(정적 import를 System32에서만 로드)을 추가했다. `dumpbin /loadconfig`로 `0800` 확인, exe 크기 변화 없음.
실제로 DLL을 심어 재현하지는 않았다.

## 확인 못 한 것과 수동 확인 절차

| 항목 | 이유 | 절차 |
|---|---|---|
| `cargo deny check` (알려진 취약점·라이선스) | 미설치, 설치하지 않기로 함 | `cargo install cargo-deny` 후 `cargo deny init`, `cargo deny check` |
| 실행 중 로드되는 DLL | 앱 미실행. shell32 등이 간접으로 다른 DLL을 올릴 수 있다 | 앱을 켜고 트레이 메뉴·테스트 알림을 한 번씩 쓴 뒤 Process Explorer의 DLL 보기에서 목록 확인 |
| 실행 중 네트워크 연결 0 | 앱 미실행 | `Get-NetTCPConnection -OwningProcess <pid>`, `Get-NetUDPEndpoint -OwningProcess <pid>` 결과가 비어 있는지 |
| 실행 중 파일·레지스트리 쓰기 | 앱 미실행 | Process Monitor에서 프로세스 이름으로 필터, `WriteFile`·`RegSetValue` 확인. Windows가 트레이·알림 때문에 대신 남기는 기록은 앱의 쓰기가 아니다 |
| 관리자 승격 없음 | 앱 미실행 | 작업 관리자 세부 정보의 "권한 상승" 열이 "아니요" |

## 범위 밖

- NFR-S7 코드 서명: 현재 exe는 서명되지 않았다(`NotSigned`). 배포 전에 필요하다.
- `crates/platform/examples/poc_probe.rs`, `tests/`, `scripts/`는 배포 exe에 들어가지 않아 소스 테스트 대상에서 뺐다.
