# custom-windows-message

Windows 알림(토스트, 카카오톡·LINE 팝업)의 **표시 위치**와 **표시 시간**을 바꾸는 초경량 상주 도구입니다.

> 상태: **Phase 2 (설정 앱)** — Windows 11에서 토스트 알림 위치를 바꿀 수 있습니다. 아직 서명된 배포판은 없습니다. 프로젝트명은 임시입니다(D-04).

## 왜 만드나

- Windows 10 이후로는 OS 설정으로 토스트 위치를 바꿀 수 없습니다. 표시 시간도 최대 5분까지만 늘릴 수 있습니다.
- 기존 도구는 고빈도 폴링을 하거나 explorer.exe에 코드를 주입합니다. 그래서 저리소스 환경이나 보안이 엄격한 회사 PC에는 맞지 않습니다.

## 사용법

`cargo build --release` 후 `target\release\custom-windows-message.exe`를 실행하면 트레이에 상주합니다.

- 트레이 메뉴: 일시정지/재개, 설정 열기, 테스트 알림, Windows 시작 시 실행(기본 꺼짐), 종료
- 설정 앱: `custom-windows-message-settings.exe`를 상주 exe 옆에 두면 "설정 열기"가 이 앱을 띄웁니다(미리보기, 테스트 알림). 없으면 메모장으로 설정 파일을 엽니다.
  설정 앱의 Test notification 은 화면에 입력 중인 값이 아니라 **저장된** 설정 위치로 뜹니다. 먼저 저장하세요.
- 설정 파일: `%APPDATA%\custom-windows-message\config.ini`. exe 옆에 `config.ini`가 있으면 그 파일을 씁니다(포터블).
  저장하면 재시작 없이 반영됩니다. 포터블로 쓸 때는 파일 변화가 적은 전용 폴더에 두세요.
  "설정 열기"로 띄운 설정 앱은 상주 앱이 보는 파일에 저장합니다. 실행 중 설정 폴더 감시가 끊기면 알림을 띄우며, 재시작해야 다시 반영됩니다.
  단, 상주 앱이 실행 중일 때 exe 옆에 `config.ini`를 **새로 만들면** 상주 앱을 재시작해야 그 파일로 바뀝니다.

```ini
enabled = true
anchor = top-center      # top-left ... bottom-right (9곳)
offset_x = 0             # 물리 픽셀, + 는 오른쪽
offset_y = 24            # 물리 픽셀, + 는 아래
monitor = primary        # primary | cursor | foreground | 1..64 (DISPLAYn)
language = auto          # auto (Windows 표시 언어) | en | ko | ja
```

하지 않는 것: 알림 내용 읽기, 다른 프로세스에 코드 주입, 네트워크 통신, 관리자 권한 요구, 시스템 설정 변경.
## 설계 원칙

1. **비침투**: 다른 프로세스에 코드를 주입하지 않습니다. 관리자 권한과 네트워크 통신 없이 동작하며, 시스템 설정을 바꾸지 않습니다.
2. **최소 리소스**: 폴링 없이 이벤트 기반으로만 동작합니다. 유휴 시 CPU 0%, 메모리 5MB 이하, exe 1MB 이하가 목표입니다.
3. **커스텀 자유도**: 9분할 위치, 오프셋, 대상 모니터를 정할 수 있습니다. 앱별 규칙은 아직 없습니다(토스트는 보낸 앱을 구분할 수 없습니다).
4. **Windows 11 우선**: Windows 10 22H2는 Phase 4에서 지원합니다.

## 로드맵

| Phase | 내용 |
|---|---|
| 0 | PoC: 토스트 창 식별·이동 가능성, 리소스 베이스라인 |
| 1 | 코어: 토스트 창 감지 → 지정 위치로 이동, 트레이, 설정 파일 |
| 2 | 설정 앱, LINE·카카오톡 팝업 이동 |
| 3 | 옵트인 모듈: 자체 창으로 표시, "확인할 때까지 표시" |
| 4 | Windows 10 22H2 지원 |

자세한 내용은 [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md), 결정 기록은 [docs/DECISIONS.md](docs/DECISIONS.md), 코드를 읽는 순서는 [docs/REVIEW_GUIDE.md](docs/REVIEW_GUIDE.md)를 참고하세요.

## 구조

```
crates/
├─ placement/  좌표 계산 (순수 로직, unsafe 금지)
├─ config/     설정 모델·파싱 (unsafe 금지)
├─ platform/   Win32 래퍼 (unsafe는 여기에만)
├─ core/       상주 exe (패키지명 custom-windows-message)
└─ settings/   설정 앱 (필요할 때만 실행, unsafe 금지)
```

## 빌드

준비물:
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발" 워크로드 + Windows SDK

```
cargo build --release
```

커밋 전에 아래를 확인합니다:

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## 라이선스

[MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 중 선택할 수 있습니다.
