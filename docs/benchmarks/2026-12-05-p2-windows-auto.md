# Windows Auto의 입력 진행과 디코딩 창 재사용

2026-12-05. 환경과 기준 리소스는 [Windows 입력 보고서](2026-12-05-p2-windows-input.md)와 같다.

## 자연 원문 진행

후보 `273dc9023f85cb2d36da6ed3f8664aa171618e3c`는 참조 정의 확인과 들여쓴 다음 줄의
재시작 경계를 포함한다. 고정 위키백과 1 MiB를 필터 없이 256회 반복한 입력에서
기본 Auto `걷다` count가 종료 코드 0, 2,304건으로 완료했다. 입력은 268,435,456바이트이며
SHA-256은 `486ea1726045498e5ebc3be127425bdefecb5b60fe98dfd2490aa60d87fd2b8d`다.

Native/npm 검증 1,819건이 통과했다. 원본 UTF-8 32 MiB 초과 파일·stdin과 CP949 호환
원문의 UTF-8·CP949·BOM UTF-16 LE/BE 파일·stdin을 포함한다. EOF 처리만으로 통과하지
않도록 입력을 디코딩 진행 창 두 개보다 크게 구성했다. 전체 JSON 결과·좌표·선택 인코딩이
일치했다. [원시 검증 JSON gzip](assets/2026-12-05-p2-windows/273dc902/validation.json.gz)

## 완료 실행의 비용

같은 위키 원문의 CP949 호환 줄로 1·16·100·256 MiB 측정을 시작했다. 완료한 34행은
예열 1회 뒤 새 프로세스 5회이며 기준·후보 순서를 교대했다. 1 MiB 15행, 16 MiB 15행,
100 MiB 4행을 보존한 뒤 반복 비용 조사를 위해 실행을 중단했다. 중단한 실행과 나머지
조건은 완료 표본에 포함하지 않았다.

| UTF-8 Auto Smart count | 감사 기준 (ms) | 후보 (ms) | 상태 |
| --- | ---: | ---: | --- |
| 1 MiB | 87.81 | 101.57 | 양쪽 완료, 후보 +15.68% |
| 16 MiB | 130.87 | 4,884.10 | 기준 입력 오류, 후보 완료 |
| 100 MiB | 131.58 | 7,296.03 | 기준 입력 오류, 후보 완료 |

기준의 오류 시간을 처리량 비교에 사용하지 않았다. 같은 디코딩 창에서 여러 배치를 확정할
때 UTF-8 검사와 앞부분 이동을 반복하는 경로를 검토했다.
[완료한 관측과 중단 상태](assets/2026-12-05-p2-windows/273dc902/encoding-partial.json)

## 창 재사용 대조

후보는 `8df91f27a70816d046b1fb79cfac4bb6ba32254f`다.
후보는 같은 창의 UTF-8 검증 결과를 공유하고, 확정된 범위의 진행점을 옮긴 뒤 버퍼를
한 번 압축한다. 비교 기준은 위 `273dc902` 산출물이다. 검색·CLI 테스트와 전체 target
Clippy, Native 인코딩·셸 검증 918건이 통과했다.

16 MiB의 같은 입력·리소스·명령에서 예열 1회와 교대 측정 5회의 중앙값을 비교했다.
모든 인코딩 조건의 전체 stdout SHA-256·종료 상태·진단이 일치했다. 이는 두 작업을 함께
정리한 후보 전체의 대조이며 개별 비용을 분리한 수치는 아니다.

| 인코딩 / 지정 | 직전 후보 (ms) | 창 재사용 (ms) |
| --- | ---: | ---: |
| UTF-8 / Auto | 4,931.42 | 426.76 |
| UTF-8 / UTF-8 | 4,924.57 | 417.37 |
| CP949 / 명시 | 5,004.00 | 446.27 |
| CP949 / Auto | 5,111.67 | 442.14 |
| UTF-16 / Auto | 5,010.73 | 434.93 |

```powershell
python -X utf8 tools/input-encoding/benchmark.py --baseline target/p2/pre-window-reuse/kfind.exe --candidate target/release/kfind.exe --baseline-revision 273dc9023f85cb2d36da6ed3f8664aa171618e3c --candidate-revision 8df91f27a70816d046b1fb79cfac4bb6ba32254f --data-dir target/p2/current-resources --sizes 16 --workload smart-auto-count --output target/p2/windows-window-reuse-ab.json
```

각 조건의 명령·입력·도구·산출물·리소스 해시, 시간·첫 stdout·PeakWorkingSetSize의
5개 관측은 [원시 대조](assets/2026-12-05-p2-windows/8df91f27/window-reuse-ab.json)에 있다.
CP949 Auto는 기준의 UTF-8·CP949 확인 입력을 실제 검색해 지원을 확인했다.
count의 첫 stdout은 집계 종료 시점이다.

큰 반환 목록은 JSON gzip으로 무손실 보존했다. 압축 해제한 바이트가 원본 JSON과
일치하는지 확인했으며, Native 918건의 결과도 [JSON gzip](assets/2026-12-05-p2-windows/8df91f27/validation-native.json.gz)에 있다.
