# 큰 토스트 확인 (C-04 / C-15 / C-23)

- 시도일: 2026-12-12 01:03~01:21 / OS: Windows 11 Pro, 빌드 26300
- 모니터: DISPLAY1(주) 2560x1440, 작업 영역 높이 1392 / DISPLAY2 1920x1080, 작업 영역 높이 1032. 알림 표시 시간 5초
- **결과: 실측하지 못했다. C-04, C-15, C-23은 모두 미확인 상태로 남는다.**
- 이유: 전체 화면 게임이 실행 중이어서 `SHQueryUserNotificationState`가 `2`(`QUNS_BUSY`)였고, 배너가 표시되지 않았다. 약 17분 기다리는 동안 계속 `2`였다. 사용자의 프로그램과 시스템 설정은 건드리지 않았다.

## 확인한 것

| 항목 | 결과 |
|---|---|
| `QUNS_BUSY` 상태에서 큰 알림 전송 | `ToastNotifier.Setting=Enabled`이고 `Show`는 오류 없이 끝났지만, `ShellExperienceHost.exe` 창의 WinEvent가 15초·12초 관찰에서 0건 |
| 테스트 알림 정리 | group `cwm-test`만 삭제. 01:20 확인 시 해당 group 잔여 0건 |
| 포터블 상주 실행·종료 | 임시 폴더의 release exe + `config.ini`(`anchor=bottom-right`)가 실행됐고 PID로 종료. `%APPDATA%\custom-windows-message\config.ini`는 전후 모두 없음. 토스트가 없었으므로 이동 동작은 확인하지 않음 |
| `cargo test --workspace`, `cargo clippy ... -D warnings` | 통과 (실패 0, 데스크톱 세션이 필요한 `#[ignore]` 7개는 실행하지 않음) |

## 확인하지 못한 것

| 항목 | 남은 질문 |
|---|---|
| C-04 큰 알림 1/3/6개 | 창 개수, 창 높이, 겹침, 작업 영역 이탈 |
| C-15 bottom-* 흔들림 | 펼쳐지는 동안의 위치 변경 횟수, 아래로 삐져나가는 크기와 시간 |
| C-23 작업 영역보다 큰 토스트 | 큰 알림의 최대 높이가 실제로 몇 px인지. 해상도·배율을 바꿀 수 없으므로 최대 높이를 재서 작은 작업 영역과 비교하는 방법만 가능 |
| `top-center`, `bottom-right` 최종 rect | 토스트가 표시되지 않아 측정 없음 |
| 테스트 알림의 모양 | hero 이미지·입력칸 2개·버튼 5개·긴 본문이 실제로 그렇게 렌더링되는지 |

## 측정값

토스트 창 측정값 없음.

## 다시 실행하는 방법

전체 화면 앱과 방해 금지가 꺼진 상태에서 실행한다. 스크립트는 상태가 `5`가 아니면 아무것도 보내지 않는다. 알림은 무음이고, 실행 중에는 화면에 테스트 알림이 뜬다.

```powershell
cargo build --release
cargo build -p platform --example poc_probe

# 1) 상주 앱 없이 OS 기본 동작 (C-04, C-23의 최대 높이)
.\scripts\test-large-toasts.ps1 -Count 1 -Seconds 20
.\scripts\test-large-toasts.ps1 -Count 3 -Seconds 40
.\scripts\test-large-toasts.ps1 -Count 6 -Seconds 60

# 2) 상주 앱을 포터블로 켠 상태 (트레이의 기존 인스턴스는 먼저 종료)
foreach ($a in 'top-center', 'bottom-right') {
    foreach ($n in 1, 3, 6) { .\scripts\test-large-toasts.ps1 -Anchor $a -Count $n -Seconds 60 }
}

# 3) 작업 영역이 더 작은 DISPLAY2
.\scripts\test-large-toasts.ps1 -Anchor bottom-right -Monitor 2 -Count 3
```

판정 기준:

- 최종 rect(`cloaked=0`인 마지막 줄)가 대상 작업 영역 안에 있는가.
- `h`의 최댓값(C-23). 대상 작업 영역 높이 이상이면 상주 앱이 알림 센터로 보고 옮기지 않는다.
- `position changes seen`: 셸의 되돌림과 앱의 재이동을 합친 횟수다. 같은 두 좌표를 계속 오가면 진동이다. probe는 콜백 시점의 rect를 읽으므로 중간 위치를 놓칠 수 있다(하한값).
- 흔들림과 겹침이 눈에 보이는지는 rect로 알 수 없으므로 육안으로 확인한다.
