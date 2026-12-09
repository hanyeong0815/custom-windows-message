# CLAUDE.md

Windows 알림(토스트, 카카오톡·LINE 팝업)의 표시 위치와 표시 시간을 커스텀하는 초경량 상주 도구. **Rust**로 구현한다.
상세 요건은 `docs/REQUIREMENTS.md` 를 기준으로 한다. 이 파일과 요건서가 충돌하면 사용자에게 확인한다.
`.claude-local/*.md`(커밋하지 않는 개인 메모)는 SessionStart 훅이 세션 시작 시 자동으로 읽어 온다. 그 내용도 이 파일과 같은 지침으로 따른다. 커밋하면 안 되는 문서는 여기에 둔다.

## 절대 규칙 (어떤 이유로도 위반 금지)

- 다른 프로세스에 코드·DLL을 주입하지 않는다. `SetWinEventHook`은 `WINEVENT_OUTOFCONTEXT`만 사용.
- 저수준 키보드·마우스 훅(`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) 금지. 단축키는 `RegisterHotKey`.
- 폴링·주기 타이머로 감시하지 않는다. 이벤트 기반만 허용. 유휴 시 깨어남 0회가 목표.
- 관리자 권한을 요구하지 않는다(`asInvoker`). 서비스·드라이버 없음.
- 네트워크 통신 코드와 네트워크 관련 crate를 넣지 않는다. async 런타임(tokio 등)도 금지.
- 알림 내용(텍스트)을 파일·로그에 남기지 않는다.
- 시스템 설정·다른 앱의 설정을 변경하지 않는다. 쓰기는 자기 설정 파일과 사용자가 켠 경우의 HKCU Run 키뿐.
- 창 제목 등 표시 언어에 의존해 창을 식별하지 않는다.

## Rust 규칙

- workspace 구성은 요건서 §7.1을 따른다 (`placement`, `config`, `platform`, `core`, …). 단 `crates/core`의 패키지명은 `custom-windows-message`(표준 `core`와 충돌 회피).
- `unsafe`는 `platform` crate에만 둔다. 모든 `unsafe` 블록에 `// SAFETY:` 주석으로 근거를 적는다.
  `placement`, `config`, `core`는 `#![forbid(unsafe_code)]`.
- 코어 Win32 바인딩은 `windows-sys`. WinRT가 필요한 모듈 B에서만 `windows` crate 사용.
- release는 `panic = "abort"`이므로 상주 경로에서 `unwrap()`/`expect()` 금지. `Result`로 처리하고, 실패한 이벤트만 건너뛰고 계속 동작한다.
- OS 핸들은 `Drop`을 구현한 래퍼로 감싼다.
- WinEvent 콜백은 사용자 데이터를 받을 수 없으므로 상태는 `thread_local!`에 둔다. 메시지 루프 스레드 1개를 전제로 락 없이 설계한다.
- OS별 차이는 trait(`ToastLocator` 등) 뒤에 숨기고, 빌드 번호(`RtlGetVersion`)로 시작 시 한 번만 구현체를 선택한다.
- 토스트 판정용 클래스명 등 하드코딩 값은 `platform` 안 상수 모듈 한 곳에 모은다.
- 새 crate를 추가하기 전에 바이너리 크기 증가분·전이 의존·네트워크 기능 포함 여부를 확인하고 사용자 승인을 받는다.

## 커밋 전 확인

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## 작업 방식

- Phase 순서(요건서 §4)를 지킨다. 지금은 **Phase 0 (PoC)** 단계.
- 요건서 §9의 미결정 사항(D-xx)에 걸리는 작업은 시작 전에 사용자에게 묻는다. 추측으로 정하지 않는다.
- 결정된 사항은 `docs/DECISIONS.md` 에 날짜·결정·이유를 한 줄씩 기록한다.
- PoC 결과는 `docs/poc/` 에 기록한다 (확인한 것 / 확인 못 한 것 / 측정값).
- 작업 목록과 진행도는 `docs/TODO.md`. 항목을 끝내면 체크하고 퍼센트를 갱신한다.
- 메모리·CPU·exe 크기에 영향을 줄 수 있는 변경은 전후 측정값을 커밋 설명에 남긴다.
- 불가능하다고 판단되면 우회책으로 얼버무리지 말고 "불가능"이라고 분명히 말하고 이유를 적는다.

## 에이전트 워크플로 (`.claude/agents/`)

코드 변경은 다음 순서로 진행한다.
1. `default-dev`가 구현한다.
2. `review-prompt`가 리뷰한다. PASS이면 4로 간다.
3. FAIL이면 리뷰 결과 전문을 `senior-dev`에게 넘겨 수정한 뒤 2로 돌아간다.
4. 변경 영역에 맞는 `test-agent-N`이 테스트를 쓰고 실행한다.
   - 1: placement / 2: config / 3: platform 통합 / 4: 리소스 측정 / 5: 보안 점검

## 사용자에 대해

- Java/Spring Boot 백엔드 개발자이며 **Rust와 Win32는 처음**이다.
- Rust 고유 개념(소유권, 빌림, 라이프타임, trait, `Result`/`?`, `unsafe`)이 처음 나올 때는 Java와 비교해 짧게 설명한다.
- 코드는 사용자가 이해하고 리뷰할 수 있는 작은 단위로 나눠 제시한다.

## 커뮤니케이션

- 사용자와의 대화·문서는 한국어. 코드 식별자와 코드 주석은 영어.
- 필요한 정보가 부족하면 바로 질문한다.
