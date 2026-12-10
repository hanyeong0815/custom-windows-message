# Phase 0 PoC: 리소스 베이스라인 (훅 + 메시지 루프 + 트레이)

- 측정일: 2026-12-11 00:53~00:58 (1회)
- 환경: Windows 11 Pro 10.0.26300, AMD Ryzen 5 5600X, rustc 1.100.1, 커밋 `e2e6f9e`
- 변경 전 수치는 없다(최초 베이스라인). 이후 변경은 이 표와 비교한다.

## 측정 방법

```
cargo build --release -p platform --example poc_probe
target\release\examples\poc_probe.exe --tray --seconds 0   (stdout은 파일로 리다이렉트)
```

PowerShell 스크립트로 밖에서 읽었다. Process Explorer는 쓰지 않았다.

| 항목 | 방법 |
|---|---|
| Private Bytes, Working Set, 핸들, 스레드, CPU 시간 | `Get-Process` |
| Private Working Set | `Win32_PerfRawData_PerfProc_Process.WorkingSetPrivate` |
| Context Switch (누적값의 차) | `Win32_PerfRawData_PerfProc_Thread.ContextSwitchesPersec`, 전체 스레드 합 |
| CPU Cycles (누적값의 차) | `QueryProcessCycleTime` |
| 같은 시간에 발생한 WinEvent 수 | 측정 스크립트가 탐침과 같은 범위(0x8000~0x800B, 0x8017~0x8018)를 `WINEVENT_OUTOFCONTEXT`로 따로 구독해 셈 |

- 시작 60초 뒤부터 약 19초 간격으로 12구간(229초)을 쟀다.
- 이어서 측정 스크립트가 만든 보이지 않는 창 1개를 10ms 간격으로 1000번 옮겨, 이벤트가 있을 때의 비용을 쟀다.
- 한 샘플 안에서도 WMI 조회에 몇 초가 걸려, context switch와 이벤트 수가 한 구간 어긋나 잡힐 수 있다.
- 종료는 해당 PID의 스레드에 `WM_QUIT`을 보냈다. 정상 종료했고 stderr는 비어 있었다(트레이 아이콘 등록 경고 없음).

## 측정값

### 메모리·핸들·스레드

| 항목 | 유휴 | 이벤트 1000건 후 | 목표 | 판정 |
|---|---|---|---|---|
| Private Bytes | 1,536,000 B (1.46 MiB) | 1,630,208 B (1.55 MiB) | 5MB 이하 | 충족 |
| Working Set | 11,280,384 B (10.8 MiB) | 11,599,872 B (11.1 MiB) | 없음 | - |
| Private Working Set | 1,105,920 B (1.05 MiB) | 1,171,456 B (1.12 MiB) | 없음 | - |
| 핸들 | 156 | 156 | 없음 | - |
| 스레드 | 1 | 3 | 메시지 루프 1개 | 아래 참고 |

스레드 3개는 마지막 유휴 구간(사용자 입력이 감지된 구간) 뒤에 관찰됐다. 추가된 2개의 context switch는 5회, 2회뿐이다. 탐침 코드는 스레드를 만들지 않으므로 OS·셸이 만든 것으로 추정하지만 확인하지 않았다.

### 유휴 구간 (조작하지 않은 상태)

"유휴"라도 다른 프로그램이 창을 만들고 없애므로, 이벤트가 없던 구간과 있던 구간을 나눠 적는다.

| 구분 | 시간 | WinEvent | 탐침 출력 줄 | Context Switch 증가 | CPU Cycles 증가 | CPU 시간 증가 |
|---|---|---|---|---|---|---|
| 이벤트도 활동도 전혀 없던 구간 5개 | 약 95초 | 0 | 0 | **0** | **0** | 0 ms |
| 입력 감지 전 전체 (00:54:17~00:57:46) | 209초 | 23 | 22 | 143 | 17,382,600 | 15.6 ms |
| 마지막 구간 (사용자 입력 감지) | 약 20초 | 66 | 25 | 256 | 18,317,960 | 0 ms |
| 12구간 합계 | 229초 | 89 | 47 | 399 | 35,700,560 | 15.6 ms |

- 이벤트가 없으면 깨어남 0회다. 타이머·폴링에 의한 주기적 깨어남은 관찰되지 않았다.
- CPU 시간은 해상도가 15.6ms라 참고용이다. 비교에는 Cycles를 쓴다.
- 출력 줄이 WinEvent 수보다 적은 것은 탐침이 최상위 창 이벤트만 출력하기 때문이다. 출력하지 않는 이벤트에도 콜백은 깨어난다.
- 마지막 구간에서 `GetLastInputInfo` 값이 바뀌었다. 누가 만든 입력인지는 알 수 없다.

### 다른 창 이벤트가 있을 때 (이동 1000회, 약 20초)

| 항목 | 증가량 | 이벤트당 (약) |
|---|---|---|
| WinEvent / 탐침 출력 줄 | 1002 / 1002 | - |
| Context Switch | 6,465 | 6.5회 |
| CPU Cycles | 826,270,310 | 82만 cycles |
| CPU 시간 | 46.9 ms | 0.05 ms (해상도 한계로 부정확) |

이벤트당 비용에는 탐침 전용 작업(`OpenProcess`, 창 상태 조회, 한 줄 출력 후 flush)이 들어 있다. 제품 비용으로 쓰면 안 된다.

### release exe 크기 (`crt-static`, `opt-level="s"`, LTO, strip)

| 파일 | 크기 | 목표 | 판정 |
|---|---|---|---|
| `poc_probe.exe` | 247,296 B (241.5 KiB) | 1MB 이하 | 충족 |
| `custom-windows-message.exe` | 202,752 B (198 KiB) | 1MB 이하 | 충족 (단, `main`이 비어 있는 뼈대) |

## NFR-P1 관련 메모

탐침은 모든 프로세스의 이벤트를 받으므로, 다른 창이 움직이면 같이 깨어난다. "깨어남 0회"는 구독한 이벤트가 없을 때만 성립했다. Phase 1에서 이벤트 범위나 대상 프로세스(`SetWinEventHook`의 `idProcess`)를 좁힐 수 있는지 확인해야 한다. 특히 `LOCATIONCHANGE`는 창이 아닌 객체(커서 등)에도 발생한다. `idProcess`로 좁히면 대상 프로세스 재시작을 따라가는 방법이 필요하다.

## 확인 못 한 것

- **유휴 10분**(요건서 §10): 약 4분만 쟀다. 연속 10분 무이벤트 환경도 아니었다.
- **알림 연속 수신**: 토스트를 보내지 않았다. 위의 이동 1000회는 대체 부하일 뿐이다.
- **모니터 연결·해제**: 물리 조작이 필요해 측정하지 못했다.
- **토스트 표시 → 이동 완료 지연**(NFR-P3): 이번 측정 범위가 아니다.
- **Process Explorer의 Cycles Delta / Context Switch Delta 화면값, ETW**: 같은 성격의 OS 카운터를 PowerShell로 읽어 대신했다.
- 사용자가 실제로 PC를 쓰는 동안의 장시간 메모리 증가: 재지 않았다. 탐침은 창 정보를 `HashMap`에 쌓으므로 장시간 값은 제품과 다를 수 있다.

수동 확인 절차

1. 위 명령으로 탐침을 실행한다.
2. 유휴: 10분간 손대지 않고 Process Explorer에서 Private Bytes, CPU Cycles Delta, CSwitch Delta를 본다.
3. 알림: `scripts\send-toast.ps1`로 토스트를 연속으로 보내며 같은 값을 본다.
4. 모니터: 연결·해제를 각각 몇 번 하고 전후 값을 비교한다.
