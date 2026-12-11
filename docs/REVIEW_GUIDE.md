# 코드 읽기 가이드

Java/Spring 개발자가 이 저장소를 처음 검토할 때의 순서입니다.

## PR 순서

`#2 (Phase 0)` → `#3 (Phase 1)` → `#4 (Phase 2)` → `#5 (Phase 2 보강)`. 앞 PR 위에 쌓은 구조라 이 순서로 병합합니다.
최종 리뷰에서 찾은 버그 수정은 #4에 있습니다.

## 먼저 실행해 보기

```
cargo build --release
target\release\custom-windows-message.exe          # 트레이에 상주
```

트레이 아이콘 → *Send test notification*. 알림이 화면 위쪽 가운데에 뜨면 정상입니다.
*Open settings*를 누르면 설정 앱이 뜹니다(두 exe가 같은 폴더에 있으므로).

## 읽는 순서 (쉬운 것부터)

| # | 파일 | 하는 일 | 새로 만나는 Rust 개념 |
|---|---|---|---|
| 1 | `crates/placement/src/lib.rs` | 앵커 + 오프셋 → 좌표 | `struct`, `enum`, `match` |
| 2 | `crates/config/src/lib.rs` | INI 문자열 → `Config` | `Result`, `?`, `&str` |
| 3 | `crates/core/src/session.rs` | "지금 옮겨야 하나" 판단 | 제네릭, `impl` |
| 4 | `crates/core/src/main.rs` | 전체 조립 | trait 구현, `Box<dyn>`, `Option` |
| 5 | `crates/platform/src/app_loop.rs` | 메시지 루프, 훅 | `unsafe`, `thread_local!`, `RefCell`, `Drop` |
| 6 | 나머지 `platform` | Win32 호출 래퍼 | FFI |

## Rust ↔ Java 대응표

| Rust | Java로 치면 | 다른 점 |
|---|---|---|
| crate | Maven 모듈 | `Cargo.toml`이 `pom.xml` |
| `struct` + `impl` | 클래스 | 상속이 없다 |
| `trait` | `interface` | `Box<dyn Trait>`가 인터페이스 타입 변수 |
| `enum` (값 포함) | sealed interface + record | `match`는 모든 경우를 처리해야 컴파일된다 |
| `Option<T>` | `Optional<T>` | `null`이 없어서 항상 이걸 쓴다 |
| `Result<T, E>` | checked exception | 예외 대신 반환값. `?`가 `throws`처럼 위로 넘긴다 |
| 소유권 | (GC가 하는 일) | 값의 주인은 하나. 주인이 사라지면 바로 해제된다 |
| `&x`, `&mut x` | 참조 | 읽기 여러 개 **또는** 쓰기 하나만 동시에 가능. 컴파일러가 검사한다 |
| `'static` | - | "프로그램이 끝날 때까지 유효" |
| `Drop` | try-with-resources의 `close()` | 선언 없이 항상 자동 호출 |
| `unsafe` | JNI 호출 | 컴파일러 보증이 없는 구간. 이 저장소는 `platform`에만 허용 |
| `thread_local!` + `RefCell` | `ThreadLocal` | `RefCell`은 빌림 규칙을 실행 중에 검사한다 |
| `#[cfg(test)] mod tests` | `src/test/java` | 같은 파일 안에 테스트를 둘 수 있다 |

## 동작 흐름 한 장

```
Windows: 토스트 창이 나타남 (EVENT_OBJECT_UNCLOAKED)
  → platform::app_loop  콜백
  → core::Resident::window_event
       query_window → ToastLocator::is_toast   (토스트인가?)
       monitor 선택 → placement::place          (어디로?)
       Session::should_move                     (지금 옮겨도 되나?)
  → platform::move_window                       (SetWindowPos)
  → 표시되는 동안만 그 창의 위치 변경 이벤트를 받아 다시 맞춤
```

## 리뷰할 때 특히 볼 곳

- `crates/platform/src/toast_locator/win11.rs` — 토스트 판정. 알림 센터와 구분하는 높이 조건 (CHECKLIST C-05)
- `crates/core/src/session.rs` — 이동 상한. 틀리면 알림이 떨리거나 중간부터 안 옮겨진다
- `crates/platform/tests/security.rs` — 절대 규칙을 자동으로 검사하는 목록. 허용 파일을 늘리는 변경은 주의해서 볼 것
