# 작업 목록

> 진행도 = 완료 항목 수 / 전체 항목 수 (항목별 난이도 가중치 없음). 마지막 갱신: 2026-12-11

| 구분 | 진행도 |
|---|---|
| Phase 0 (PoC) | 13 / 17 — **76%** |
| Phase 1 (코어 MVP) | 0 / 13 — **0%** |
| Phase 2 (확장) | 0 / 3 — **0%** |
| Phase 3 (옵트인 모듈 B) | 0 / 5 — **0%** |
| Phase 4 (Windows 10) | 0 / 2 — **0%** |
| 배포 | 0 / 4 — **0%** |
| **전체** | **13 / 44 — 30%** |

## Phase 0 — PoC (76%)

준비
- [x] 개발 환경: rustup stable, MSVC, Windows SDK, rust-analyzer
- [x] Cargo workspace 뼈대, release 프로파일, crt-static
- [x] 문서 정리: README, DECISIONS, 라이선스 (D-01, D-02 결정)
- [x] Claude 에이전트 8개와 워크플로 설정
- [ ] 보조 도구 준비: Inspect.exe, Spy++, Process Explorer, cargo-deny
- [x] `windows-sys` 의존성 추가 (사용자 승인)
- [x] 매니페스트 임베드: asInvoker, PerMonitorV2 (링커 옵션 방식, 추가 crate 없음)

PoC 체크리스트 (요건서 §8)
- [x] 토스트 창의 소유 프로세스·클래스명·스타일 확인, 언어 비의존 판정 조건 결정
- [x] 가장 빨리 오는 WinEvent 확인 (CREATE / SHOW / LOCATIONCHANGE)
- [x] 다른 프로세스 소유 토스트에 `SetWindowPos`가 동작하는지, OS가 위치를 되돌리지 않는지
- [ ] 이동할 때 원래 위치에서 깜빡임이 보이는지
- [x] 토스트가 여러 개 쌓일 때 각 창의 구조
- [x] 방식 A에서 발신 앱 식별 가능 여부 (FR-13)
- [ ] LINE·카카오톡 PC 팝업 창의 식별 조건
- [ ] `UserNotificationListener`를 비패키지 앱에서 쓸 수 있는 조건
- [x] 리소스 베이스라인 측정 (훅 + 메시지 루프 + 트레이)

마무리
- [x] PoC 결과를 `docs/poc/`에 기록하고 NFR-P 목표 수치 확정

## Phase 1 — 코어 MVP (0%)

- [ ] `os_version`: `RtlGetVersion` → 기능 플래그
- [ ] `ToastLocator` trait과 Win11 구현
- [ ] FR-01 토스트 표시 이벤트 감지 (`SetWinEventHook`, out-of-context)
- [ ] FR-02 9분할 프리셋 + 픽셀 오프셋 (placement)
- [ ] FR-03 대상 모니터 선택: 주 모니터 / 커서 위치 / 포그라운드 창 / 지정 모니터
- [ ] FR-04 모니터 구성 변경 감지 후 재계산
- [ ] FR-05 Per-Monitor DPI V2, 배율이 다른 모니터에서도 정확한 위치
- [ ] FR-06 여러 토스트를 겹치지 않게 배치
- [ ] FR-07 트레이: 일시정지·재개, 설정 열기, 테스트 알림, 종료
- [ ] FR-08 설정 파일 + 변경 감지 (**D-03 형식 결정 필요**)
- [ ] FR-09 자동 시작 (HKCU Run, 기본 OFF)
- [ ] FR-10 포터블 실행
- [ ] 검증: 테스트 매트릭스, 리소스 측정, 보안 자가 점검 (요건서 §10)

## Phase 2 — 확장 (0%)

- [ ] FR-11 설정 앱 (별도 exe, 미리보기, 테스트 알림)
- [ ] FR-12 LINE·카카오톡 팝업 이동 (LINE 우선)
- [ ] FR-13 앱별 규칙

## Phase 3 — 옵트인 모듈 B (0%)

- [ ] FR-B1 기본 OFF, 무엇을 읽는지 설명하고 알림 액세스 동의 받기
- [ ] FR-B2 자체 오버레이 창 (N초 / 확인할 때까지 / 마우스 오버 시 정지)
- [ ] FR-B3 원본 배너 숨김 안내 (레지스트리 변경 없음)
- [ ] FR-B4 알림 내용은 메모리에서만 다루고 사용 후 폐기
- [ ] FR-B5 앱별 표시 시간 규칙

## Phase 4 — Windows 10 22H2 (0%)

- [ ] `ToastLocator` Win10 구현
- [ ] Win10 테스트 매트릭스 검증

## 배포 (0%)

- [ ] D-04 프로젝트명 확정
- [ ] D-05 배포 형태 결정 (포터블 zip / MSIX / 인스톨러)
- [ ] NFR-S7 코드 서명
- [ ] 첫 릴리스 보안 자가 점검과 릴리스
