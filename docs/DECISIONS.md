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
