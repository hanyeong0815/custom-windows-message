# 결정 기록

| 날짜 | 결정 | 이유 |
|---|---|---|
| 2026-12-09 | D-01 구현 언어: Rust | 리소스·메모리 안전성·보안 요건 충족 (요건서 §9) |
| 2026-12-10 | D-02 라이선스: MIT OR Apache-2.0 | Rust 생태계 관례, 소스 공개(NFR-S8) |
| 2026-12-10 | D-04 프로젝트명: 확정 전까지 저장소명 `custom-windows-message` 사용 | 임시. exe 이름도 동일 |
| 2026-12-10 | 상주 exe crate: 폴더 `crates/core`, 패키지명 `custom-windows-message` | `core`는 Rust 표준 라이브러리와 이름 충돌 |
| 2026-12-10 | `.claude/`는 커밋, 비공개 메모는 `.claude-local/`(gitignore, 세션 시작 시 자동 로드) | 에이전트·설정 공유, 개인 메모 분리 |
| 2026-12-10 | `windows-sys` 0.101 추가 (platform). feature는 쓰는 API만 켠다 | Win32 호출에 필수. 전이 의존은 `windows-link` 1개, 네트워크 없음 |
| 2026-12-10 | 매니페스트는 `embed-resource` 대신 MSVC 링커 옵션(`/MANIFEST:EMBED`)으로 임베드 | 빌드 의존 crate 약 20개를 피함. 아이콘 리소스는 Phase 1 트레이 작업 때 다시 판단 |
| 2026-12-11 | 토스트 판정: 클래스 + exe + 창 높이 < 작업 영역 높이 (임시, CHECKLIST C-05) | 알림 센터와 클래스·프로세스·스타일이 같음 |
| 2026-12-11 | 전역 훅은 CLOAKED/UNCLOAKED만, LOCATIONCHANGE는 토스트 표시 중 그 pid/tid에만 | 전역 위치 이벤트는 커서 이동마다 깨어남 (NFR-P1) |
| 2026-12-11 | NFR 목표 유지: Private Bytes 5MB 이하, exe 1MB 이하, 유휴 깨어남 0회 | 베이스라인 1.46MiB / 0.24MB / 이벤트 없는 구간 0회 |
| 2026-12-11 | D-03 설정 형식: INI 스타일 `key = value`, 직접 파싱 (임시, CHECKLIST C-08) | 새 crate 승인 없이 가능, 크기 증가 최소 |
| 2026-12-11 | 링커 옵션 `/DEPENDENTLOADFLAG:0x800` 추가 | 포터블 실행 시 exe 폴더에 심은 DLL(dwmapi 등) 로드 차단 |
| 2026-12-12 | 설정 앱 실행 인자는 `--portable`/`--appdata`만 (경로는 받지 않음) | 상주 앱과 설정 앱이 같은 설정 파일을 보게 함 |
| 2026-12-12 | 설정 앱 저장은 기존 파일의 값만 바꾼다(주석 유지). 파싱 실패 시에는 기본 형식으로 다시 쓴다 | 사용자가 직접 쓴 주석 보존 (CHECKLIST C-17) |
| 2026-12-12 | 사용자 결정: D-03 INI 유지, 오프셋은 화면 좌표 방향 유지, Phase 3 보류, 표시 언어는 한국어·일본어 추가 (C-08/C-09/C-12/C-18/C-07) | 체크리스트 선택 응답 |
| 2026-12-12 | 카카오톡 팝업 수집: `EVA_Window_Dblclk` 310x130, WS_POPUP, EX=LAYERED\|TOOLWINDOW\|TOPMOST, 앱이 직접 슬라이드 애니메이션, 그림자 창 `KakaoTalkShadowWndClass` 동반 | scripts/capture-popup.ps1 실측 (FR-12 근거) |
| 2026-12-12 | FR-12 카카오톡 팝업 이동 PoC 착수 (`kakao_popup_probe`, 설계 `docs/design/popup-fr12.md`) | 사용자 승인 ("시작해주고"), Phase 2 작업 |
| 2026-12-13 | UI 언어: Windows 표시 언어를 자동으로 따르고 설정 파일 `language = auto\|en\|ko\|ja`로 덮어쓴다 (임시, CHECKLIST C-34) | 표시 언어가 ko/ja면 설정 없이 동작하고, 다른 언어의 Windows에서도 고를 수 있게 함. 설정 창의 선택 컨트롤은 요청 전까지 넣지 않음 |
| 2026-12-13 | 숨은 창에 `TaskbarCreated` 메시지 하나만 `ChangeWindowMessageFilterEx`로 허용 | 관리자 권한으로 직접 실행해도 Explorer 재시작 뒤 트레이 아이콘이 돌아오게 함 (CHECKLIST C-32) |
