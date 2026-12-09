# 알림 위치·표시시간 커스텀 도구 — 요구사항 정의서

> 상태: 초안 v0.2 (2026-12-09) / 구현 언어: **Rust** (D-01 확정) / 프로젝트명: 미정(D-04)
> 이 문서는 Claude Code에 넘기기 위한 요건 정의서다. 미결정 항목(§9)은 구현 전에 반드시 사용자에게 확인한다.

---

## 1. 배경과 목적

- Windows 토스트 알림, 카카오톡·LINE 알림은 화면 오른쪽 아래에 짧게 표시된다. 화면이 크거나 멀티 모니터 환경에서는 놓치기 쉽다.
- Windows 10 이후 토스트 표시 위치는 OS 설정으로 변경할 수 없다. 표시 시간은 OS 설정(접근성 > 시각 효과)으로 최대 5분까지만 늘릴 수 있다.
- 기존 도구(TopNotify, Windhawk 모드)는 위치 변경을 지원하지만, 각각 고빈도 폴링(초당 100회 감시) 또는 explorer.exe 코드 주입 방식이라 **저리소스·회사 환경 사용**이라는 목표와 맞지 않는다.

**목적**: 알림의 표시 위치(멀티 모니터 포함)와 표시 시간을 사용자가 자유롭게 정할 수 있고, 성능에 민감한 사용자와 보안이 엄격한 회사 환경에서도 납득할 수 있는 **초경량·비침투형** 상주 도구를 만든다.

## 2. 대상 사용자

1. 대형 모니터·멀티 모니터 사용자로 알림을 자주 놓치는 사람
2. 연락 확인이 중요한 회사원 (회사 PC, 관리자 권한 없음, EDR/백신·AppLocker 등 보안 정책 존재)
3. 상주 프로그램의 CPU·메모리 사용량에 민감한 사용자

## 3. 설계 원칙 (충돌 시 위에 있는 것이 우선)

1. **비침투(보안)**: 다른 프로세스에 코드를 주입하지 않고, 관리자 권한·네트워크·시스템 설정 무단 변경 없이 동작한다.
2. **최소 리소스**: 유휴 시 CPU 깨어남 0회를 목표로 한다. 폴링 금지, 이벤트 기반만 허용.
3. **커스텀 자유도**: 위치·대상 모니터·표시 시간·앱별 규칙을 사용자가 정할 수 있다.
4. **Windows 11 우선, Windows 10 대비 구조**: 초기 지원은 Win11만. 단 OS 의존 코드는 교체 가능한 계층에 격리한다.

## 4. 기능 구성과 단계 (Phase)

| Phase | 내용 | 비고 |
|---|---|---|
| 0 | PoC: 토스트 창 식별·이동 가능성, 깜빡임, 리소스 베이스라인 측정 | §8 체크리스트 |
| 1 | **코어(방식 A)**: OS 토스트 창을 감지해 지정 위치로 이동. 트레이, 설정 파일 | MVP |
| 2 | 설정 앱(별도 exe), 카카오톡·LINE 자체 팝업 창 이동 | |
| 3 | **옵트인 모듈(방식 B)**: 알림 내용을 받아 자체 창으로 표시, "확인할 때까지 표시" | 사용자 동의 필수 |
| 4 | Windows 10 (22H2) 지원 | 구조는 Phase 1부터 대비 |

- **방식 A**: 알림 내용을 읽지 않는다. 창 위치만 바꾼다. 표시 시간은 OS 설정 범위(최대 5분)를 넘을 수 없다.
- **방식 B**: `UserNotificationListener`로 알림을 받아 자체 오버레이 창을 그린다. 표시 시간 제한이 없다. 대신 OS의 알림 액세스 동의가 필요하고, 회사 정책으로 막혀 있으면 동작하지 않는다. **코어만으로도 쓸모 있어야 한다.**

## 5. 기능 요구사항

### 5.1 코어 (Phase 1)

| ID | 요구사항 |
|---|---|
| FR-01 | 토스트 창 표시를 **이벤트로** 감지한다 (`SetWinEventHook` + `WINEVENT_OUTOFCONTEXT`). 타이머 폴링 금지. |
| FR-02 | 위치 지정: 9분할 프리셋(상·중·하 × 좌·중·우) + 픽셀 오프셋(x, y). |
| FR-03 | 대상 모니터: 주 모니터 / 마우스 커서가 있는 모니터 / 포그라운드 창의 모니터 / 특정 모니터 지정. |
| FR-04 | 모니터 구성 변경(연결·해제·해상도·배율 변경)을 이벤트로 감지해 재계산한다 (`WM_DISPLAYCHANGE`, `WM_DPICHANGED` 등). |
| FR-05 | Per-Monitor DPI Awareness V2로 동작하며, 배율이 다른 모니터 간에도 위치가 정확해야 한다. |
| FR-06 | 여러 토스트가 쌓일 때(스택) 지정 위치 기준으로 겹치지 않게 배치한다. |
| FR-07 | 트레이 아이콘: 일시정지/재개, 설정 열기, 테스트 알림, 종료. |
| FR-08 | 설정은 사용자 영역 파일(`%APPDATA%\<앱명>\`)에 저장. 파일 변경을 이벤트로 감지해 재시작 없이 반영한다. |
| FR-09 | 자동 시작은 `HKCU\...\Run` 사용(관리자 불필요). 기본값 OFF, 사용자가 켠다. |
| FR-10 | 포터블 실행 지원(설치 없이 exe 단독 실행 가능). |

### 5.2 확장 (Phase 2)

| ID | 요구사항 |
|---|---|
| FR-11 | 설정 앱은 별도 exe로, 필요할 때만 실행한다. 위치 미리보기와 테스트 알림 버튼 제공. |
| FR-12 | 카카오톡·LINE PC의 자체 알림 팝업 창을 감지해 지정 위치로 이동한다. (카카오톡은 앱 자체에 표시 위치 설정이 있으므로 LINE 우선) |
| FR-13 | 앱별 규칙(위치·모니터·사용 여부). 방식 A에서 발신 앱 식별이 가능한지는 PoC 확인 항목. |

### 5.3 옵트인 모듈 B (Phase 3)

| ID | 요구사항 |
|---|---|
| FR-B1 | 기본 OFF. 켤 때 무엇을 읽는지 설명하고 OS 알림 액세스 동의를 받는다. |
| FR-B2 | 자체 오버레이 창으로 알림을 표시. 표시 시간: N초 / 클릭·단축키로 확인할 때까지 / 마우스 오버 시 타이머 정지. |
| FR-B3 | 원본 배너 숨김은 **프로그램이 레지스트리를 바꾸지 않고**, 사용자가 OS 설정에서 앱별 "알림 배너 표시"를 끄도록 안내한다. |
| FR-B4 | 알림 내용은 메모리에서만 다루고, 표시 후 폐기한다. 디스크·로그에 남기지 않는다. |
| FR-B5 | 앱별 규칙 예: 카카오톡은 확인할 때까지, 그 외는 5초. |

## 6. 비기능 요구사항

### 6.1 리소스 (Phase 0 베이스라인 측정 후 수치 확정)

| ID | 요구사항 | 잠정 목표 |
|---|---|---|
| NFR-P1 | 유휴 시 CPU | 0% (타이머·애니메이션·폴링 없음, 깨어남 0회) |
| NFR-P2 | 상주 프로세스 메모리 (Private Bytes) | 5MB 이하 |
| NFR-P3 | 토스트 표시 → 이동 완료 지연 | 원래 위치가 눈에 띄지 않을 수준 (PoC에서 측정 후 수치화) |
| NFR-P4 | 외부 런타임 의존 | 없음. CRT 정적 링크(`crt-static`)로 VC++ 재배포 패키지도 불필요 |
| NFR-P5 | 상주 exe 크기 | 1MB 이하 목표 (release 프로파일 §7.3) |
| NFR-P6 | 리소스에 영향을 주는 변경은 전후 측정값을 남긴다 | §10 측정 방법 |
| NFR-P7 | 상주 프로세스는 async 런타임(tokio 등)·스레드 풀을 쓰지 않는다 | 메시지 루프 1개 |

### 6.2 보안 (위반 금지)

| ID | 요구사항 |
|---|---|
| NFR-S1 | **다른 프로세스에 코드·DLL을 주입하지 않는다.** in-context 훅, `CreateRemoteThread`, `SetWindowsHookEx`의 전역 훅 금지. |
| NFR-S2 | 저수준 키보드·마우스 훅(`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) 금지. 단축키는 `RegisterHotKey`만 사용. |
| NFR-S3 | 관리자 권한 불필요. 매니페스트는 `asInvoker`. 서비스·드라이버 없음. |
| NFR-S4 | **네트워크 통신 0.** 텔레메트리·업데이트 확인 없음. 네트워크 관련 라이브러리를 링크하지 않는다. |
| NFR-S5 | 시스템 설정·다른 앱 설정을 무단으로 변경하지 않는다. 쓰기는 자기 설정 파일과 HKCU Run 키(사용자가 켰을 때)만. |
| NFR-S6 | 알림 내용을 저장·로깅하지 않는다. 디버그 로그는 옵트인이며 내용(텍스트) 미포함. |
| NFR-S7 | 배포 바이너리는 코드 서명한다 (SmartScreen·AppLocker/WDAC 대응). |
| NFR-S8 | 소스를 공개해 보안 담당자가 검증할 수 있게 한다 (D-02에서 확정). |

### 6.3 호환성·유지보수

| ID | 요구사항 |
|---|---|
| NFR-C1 | 초기 대상: 지원 중인 Windows 11 빌드. Windows 10 22H2는 Phase 4. |
| NFR-C2 | **창 제목 등 표시 언어에 의존하지 않는다.** 클래스명·소유 프로세스·창 스타일 등 언어 비의존 속성으로 식별한다 (한국어·일본어·영어 Windows 혼재 환경). |
| NFR-C3 | OS 분기는 OS 이름이 아니라 빌드 번호(`RtlGetVersion`) 기반의 기능 플래그로 한다. |
| NFR-C4 | OS 의존 코드는 platform 계층에만 둔다. 상위 로직은 인터페이스만 안다. |
| NFR-C5 | Win11 전용 외형(둥근 모서리, Mica 등)은 실패해도 무시되는 장식 계층으로 둔다. |

## 7. 아키텍처 (Rust)

### 7.1 Cargo workspace 구성

```
<repo>/
├─ Cargo.toml              # [workspace] + 공통 release 프로파일
├─ .cargo/config.toml      # crt-static 등 빌드 플래그
├─ crates/
│  ├─ placement/  (lib)    좌표 계산. 순수 로직, OS 비의존, unsafe 금지 → 단위 테스트 집중
│  ├─ config/     (lib)    설정 모델·파싱·검증. OS 비의존, unsafe 금지
│  ├─ platform/   (lib)    Win32 래퍼. unsafe는 이 crate에만 존재
│  │   ├─ toast_locator/   trait ToastLocator + win11.rs / win10.rs
│  │   ├─ monitor.rs       모니터 목록·작업 영역·DPI
│  │   ├─ window_mover.rs  SetWindowPos 래퍼
│  │   ├─ win_event.rs     SetWinEventHook(out-of-context) 등록·해제
│  │   ├─ tray.rs          트레이 아이콘·메뉴
│  │   └─ os_version.rs    RtlGetVersion → 기능 플래그
│  ├─ core/       (bin)    상주 exe. 메시지 루프 + 조립만. unsafe 금지
│  ├─ settings/   (bin)    설정 앱 (Phase 2)
│  └─ module-b/   (bin)    옵트인 모듈 (Phase 3)
├─ res/                    매니페스트, 아이콘
└─ docs/                   REQUIREMENTS.md, DECISIONS.md, poc/
```

- 의존 방향: `core → platform, placement, config` / `platform → placement`(좌표 타입만) / `placement`, `config`는 다른 내부 crate에 의존하지 않는다.
- Java에 비유하면 crate = Maven 모듈, trait = interface. OS별 구현체는 시작 시 빌드 번호로 한 번 선택해 `Box<dyn ToastLocator>`로 보관한다.
- 토스트 판정용 클래스명 등 하드코딩 값은 `platform` 안의 상수 모듈 한 곳에 모은다.

### 7.2 Win32 바인딩과 의존 crate 방침

| 용도 | crate | 비고 |
|---|---|---|
| Win32 API (코어) | `windows-sys` | Microsoft 공식. 원시 바인딩이라 가볍고 컴파일이 빠름 |
| WinRT (`UserNotificationListener`, 모듈 B 전용) | `windows` | 코어에는 넣지 않는다 |
| 매니페스트·아이콘 임베드 | `embed-resource` 등 (build-dependency) | 실행 바이너리에는 포함되지 않음 |
| 설정 파싱 | D-03에서 결정 | 후보: `serde` + `toml`/`serde_json`. 크기 증가분을 측정 후 결정 |

- **새 crate 추가 시**: 바이너리 크기 증가분, 전이 의존, 네트워크 기능 포함 여부를 확인하고 사용자 승인 후 추가.
- 금지: async 런타임(tokio, async-std), HTTP/소켓 계열 crate, 로깅 프레임워크의 원격 전송 기능.

### 7.3 빌드 설정

```toml
# Cargo.toml (workspace)
[profile.release]
opt-level = "s"        # 크기 우선. "z"와 비교 측정 후 확정
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

```toml
# .cargo/config.toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

- 상주 exe는 `#![windows_subsystem = "windows"]`로 콘솔 창을 띄우지 않는다.
- 매니페스트: `requestedExecutionLevel = asInvoker`, `dpiAwareness = PerMonitorV2`.
- 대상: `x86_64-pc-windows-msvc`. ARM64(`aarch64-pc-windows-msvc`)는 이후 검토.

### 7.4 Rust 특유의 설계 주의점

- **WinEvent 콜백에는 사용자 데이터 포인터가 없다.** 콜백(`extern "system" fn`)에서 상태에 접근하려면 `thread_local!` 등에 상태를 둔다. 메시지 루프 스레드 1개 전제이므로 락이 필요 없게 설계한다.
- **`panic = "abort"`이므로 패닉 = 프로세스 종료.** 상주 경로에서는 `unwrap()`/`expect()`를 쓰지 않고 `Result`로 처리한다. 실패 시 해당 이벤트만 건너뛰고 계속 동작한다.
- **`unsafe`는 `platform`에만.** 각 `unsafe` 블록에는 `// SAFETY:` 주석으로 안전 근거를 적는다. `placement`, `config`, `core`는 `#![forbid(unsafe_code)]`.
- 핸들(HWINEVENTHOOK, 트레이 아이콘 등)은 `Drop`을 구현한 래퍼로 감싸 해제 누락을 막는다.

### 설정 파일 예시 (형식은 D-03에서 확정)

```json
{
  "enabled": true,
  "placement": { "anchor": "top-center", "offsetX": 0, "offsetY": 24 },
  "monitor": { "mode": "cursor" },
  "stack": { "direction": "down", "gap": 8 },
  "rules": [
    { "app": "LINE", "placement": { "anchor": "middle-right" } }
  ],
  "moduleB": { "enabled": false, "defaultDuration": "5s", "rules": [ { "app": "KakaoTalk", "duration": "until-ack" } ] }
}
```

## 8. Phase 0 PoC 체크리스트

결과는 `docs/poc/` 에 기록한다.

- [ ] Win11에서 토스트 창의 소유 프로세스·클래스명·스타일을 Inspect/Spy++로 확인하고, 언어 비의존 판정 조건을 정한다
- [ ] 어떤 WinEvent(`EVENT_OBJECT_CREATE` / `SHOW` / `LOCATIONCHANGE` 등)가 가장 이르게 오는지
- [ ] 다른 프로세스 소유 토스트 창에 `SetWindowPos`가 동작하는지, OS가 위치를 되돌리지 않는지
- [ ] 이동 시 원래 위치에서 깜빡임이 보이는지 (표시 애니메이션과의 경합)
- [ ] 토스트 여러 개가 쌓일 때 각 창의 구조
- [ ] 방식 A에서 발신 앱을 식별할 수 있는지 (FR-13)
- [ ] LINE·카카오톡 PC 팝업 창의 식별 조건
- [ ] `UserNotificationListener`를 비패키지 데스크톱 앱에서 쓸 수 있는 조건(패키지 ID 필요 여부), 변경 이벤트 수신 여부
- [ ] 리소스 베이스라인: 최소 구현(훅 + 메시지 루프 + 트레이)의 메모리·유휴 CPU

## 9. 미결정 사항 (구현 전 사용자 확인 필수)

| ID | 항목 | 선택지 | 메모 |
|---|---|---|---|
| ~~D-01~~ | 구현 언어 | **Rust 확정 (2026-12-09)** | 리소스·메모리 안전성·보안 요건을 모두 만족. C++은 메모리 안전성, C#은 메모리 사용량에서 탈락 |
| ~~D-02~~ | 라이선스 | **MIT OR Apache-2.0 확정 (2026-12-10)** | 코드 서명 인증서 비용, NFR-S8 |
| D-03 | 설정 파일 형식 | JSON / TOML / INI | 파서 크기·의존성 고려 |
| D-04 | 프로젝트명 | — | |
| D-05 | 배포 형태 | 포터블 zip / MSIX / 인스톨러 | MSIX는 모듈 B의 패키지 ID 문제 해결 수단이 될 수 있음 |

## 10. 검증

### 리소스 측정
- 도구: Process Explorer(Private Bytes, CPU Cycles Delta, Context Switch Delta), 성능 모니터, 필요 시 ETW(WPR/WPA)
- 조건: 유휴 10분 / 알림 연속 수신 / 모니터 연결·해제
- 판정: 유휴 중 Context Switch Delta가 0에 수렴할 것 (깨어남 없음)

### 테스트 매트릭스 (Phase 1)
- OS: 지원 중인 Win11 빌드 (24H2 이상)
- 표시 언어: 한국어 / 일본어 / 영어
- 모니터: 단일 / 2대(배율 동일) / 2대(배율 상이, 예: 100% + 150%) / 세로 모니터 포함
- 작업 표시줄 위치·자동 숨김 변경
- 알림 원천: 시스템 테스트 알림, Teams/Outlook 등 일반 앱, LINE·카카오톡

### 코드 품질 (커밋 전)
- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings` (core는 `clippy::unwrap_used`, `clippy::expect_used` deny)
- `cargo test --workspace` (placement·config 단위 테스트 필수)

### 보안 자가 점검 (릴리스마다)
- import 테이블에 네트워크 API(ws2_32, winhttp, wininet 등)가 없을 것 (`dumpbin /imports`로 확인)
- 매니페스트 `asInvoker` 확인
- 다른 프로세스 핸들을 쓰기 권한으로 열지 않을 것
- `cargo deny check`: 의존 crate의 알려진 취약점·라이선스·금지 crate 검사
- `unsafe` 블록이 `platform` 밖에 없을 것, 모두 `// SAFETY:` 주석이 있을 것

## 11. 개발 환경

- Windows 11 개발 PC
- Rust: rustup으로 stable 설치, 타깃 `x86_64-pc-windows-msvc`
- MSVC 링커: Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발" 워크로드 + Windows SDK (Rust MSVC 타깃에 필수)
- 보조 도구: Inspect.exe(Windows SDK 포함), Spy++(Visual Studio 포함), Process Explorer, `cargo-deny`
- 에디터: VS Code + rust-analyzer 또는 RustRover

## 12. 개발자 배경 (Claude Code 참고용)

- 사용자는 Java/Spring Boot 백엔드 개발자이며 **Rust·Win32는 처음**이다.
- Rust 고유 개념(소유권, 빌림, 라이프타임, trait, `Result`/`?`, `unsafe`)이 처음 등장할 때는 Java와 비교해 짧게 설명한다.
- 한 번에 큰 코드를 쓰기보다, 사용자가 이해하고 리뷰할 수 있는 단위로 나눠 진행한다.
