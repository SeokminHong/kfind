# 검색 요약과 전체 출력의 통합 측정

감사 기준 `755a9cb239af3e1d90d747668a174e0e76bd3b99`과 비교 후보
`1c5e9850f72f36dded30d751574082fbfd8245e7`을 Apple M1 Max, macOS 26.6.2,
Rust 1.97.0, Node.js 26.11.1에서 비교했습니다. 두 빌드를
`cargo build --locked --release -p kfind-cli`로 만들고
[지역 입력 측정의 해시로 고정한 리소스](2026-12-04-input-regions.md)를 사용했습니다.
RSS는 `/usr/bin/time -l`로 측정한 프로세스 전체의 최대 상주 메모리입니다.

## 256 MiB 희소 단일 행

색상 없는 Raw와 Auto 텍스트 출력은 각각 268,435,456바이트였고 원문 해시와
같았습니다. Raw 텍스트 출력은 코드 0, Auto 텍스트 출력은 `presentation-limit`와
코드 2를 반환했습니다. 두 빌드가 반환한 Raw JSON Lines 335,544,752바이트의
해시도 일치했습니다. 텍스트 출력은 단회 관측입니다. JSON Lines는 한 번 예열한 뒤
순서를 바꿔 다섯 번 실행한 중앙값입니다. JSON Lines 원문에는 이스케이프할 문자가
포함돼 있습니다.

| 범위와 출력 | 전체 실행 (ms) | 최대 RSS (MiB) |
| --- | ---: | ---: |
| Raw 텍스트 | 3,044.37 → 2,027.69 | 731.94 → 732.17 |
| Auto 텍스트 | 6,989.10 → 6,811.53 | 582.41 → 582.66 |
| Raw JSON Lines | 639.40 → 488.79 | 1,055.20 → 732.33 |
| Raw count | 89.96 → 89.40 | 64.38 → 64.42 |
| Auto count | 436.70 → 394.61 | 64.78 → 64.86 |

count는 텍스트 출력과 같은 원문에서 측정했습니다. 두 범위 모두 줄 하나를
집계하고 코드 0을 반환했습니다. 표의 count 수치는 단회 관측입니다.

## 밀집 정밀 요약

구두점 없이 `사용자가 입력을 검증했다 `를 반복한 파일을 `--precise --count`로
검색했습니다. 모두 일치 줄 하나, `verification-limit`, 종료 코드 2가 일치했습니다.
한 번 예열하고 순서를 바꿔 다섯 번 실행한 중앙값입니다.

| 입력과 범위 | 질의 | 전체 실행 (ms) | 최대 RSS (MiB) |
| --- | --- | ---: | ---: |
| 1 MiB Raw | 복합 | 304.75 → 262.57 | 134.59 → 83.97 |
| 4 MiB Raw | 복합 | 1,000.77 → 836.51 | 304.94 → 83.91 |
| 8 MiB Raw | 복합 | 1,940.14 → 1,629.55 | 518.86 → 83.95 |
| 16 MiB Raw | 복합 | 3,811.34 → 3,156.04 | 945.67 → 83.94 |
| 8 MiB Raw | 단일 | 2,140.66 → 1,881.17 | 410.95 → 83.39 |
| 8 MiB Auto | 복합 | 1,962.73 → 1,775.63 | 518.86 → 83.78 |

같은 복합 Raw 질의에서 `--count` 대신 `--json`을 지정하면 원문 전체와 상세
근거를 출력합니다. 1·8 MiB에서 기준을 두 번, 후보를 한 번 예열한 뒤 순서를
바꿔 다섯 번 실행했습니다. 두 빌드의 출력 바이트와 SHA-256, 종료 코드 2,
첫 진단이 일치했습니다.

| 입력 | 출력 바이트 | 첫 진단 | 전체 실행 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| ---: | ---: | --- | ---: | ---: |
| 1 MiB | 34,659,606 | `verification-limit` | 2,977.38 → 2,903.16 | 319.30 → 264.98 |
| 8 MiB | 160,713,398 | `limited` | 22,812.29 → 22,563.63 | 1,575.66 → 1,273.80 |

## 경로 정렬과 병렬 JSON Lines

파일 여덟 개 중 일곱 개는 약 32 MiB인 일치 줄 하나와 앞뒤 문맥 줄을
포함합니다. 첫 파일은 일치가 없습니다. `--raw --json --context 1 --sort path`로
검색했으며 작업자 수와 무관하게 21개 레코드의 전체 234,885,623바이트가
일치했습니다. 빈도가 높은 짧은 줄의 대조에서는 1,540개 레코드와 50,293,593바이트가
일치했습니다. 각 조건에서 한 번 예열하고 순서를 바꿔 다섯 번 실행한 중앙값입니다.

| 작업자 | 대형 줄 전체 실행 (ms) | 대형 줄 최대 RSS (MiB) | 밀집 짧은 줄 전체 실행 (ms) | 밀집 짧은 줄 최대 RSS (MiB) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 361.88 → 334.94 | 239.20 → 175.39 | 636.24 → 638.73 | 64.28 → 64.31 |
| 2 | 350.64 → 329.24 | 332.53 → 253.58 | 508.81 → 507.01 | 67.16 → 67.28 |
| 4 | 367.09 → 338.51 | 523.22 → 459.44 | 505.77 → 593.56 | 73.02 → 69.22 |
| 8 | 381.61 → 347.97 | 763.17 → 731.19 | 486.09 → 623.17 | 82.27 → 69.75 |

4 MiB 대기열 예산은 대기열에 적재된 레코드의 원문과 메타데이터를 계산합니다.
큰 레코드를 직접 전달하는 작업자는 출력기가 그 파일을 읽기 시작할 때까지 해당
원문을 보관합니다. 검색기의 입력 버퍼도 작업자별로 존재합니다. 따라서 여덟 작업자의
대형 줄 처리 RSS에는 대기열 예산 외에 각 작업자가 보관한 자료가 포함됩니다.
256 MiB Raw의 할당 계측에서 레코드 원문이 268,451,840바이트를 보유했습니다.
[할당 스택과 VM 영역](2026-12-04-settled-recovery.md)

## 검색 범위 회귀

복합 Markdown은 file과 stdin에서 각각 46,001개 범위를 반환했습니다. Node WASM
메모리 검색에서도 형식 힌트에 관계없이 같은 핵심·어절 범위와 원문 조각을
반환했습니다. 독립 두벌식 2,622건의 최종 CLI 반환은 직전 평가와 일치했습니다.
고정 평가 12,408개 실행, 지역 표현 비교 5,040건과 자연 교정 66건은
[검색 범위 회귀 보고서](2026-12-04-settled-precision.md#검색-범위-회귀)에 기록했습니다.

## 관측과 재현

[텍스트 출력](assets/p1-output-audit-plain.json) ·
[count](assets/p1-output-audit-count.json) ·
[JSON Lines](assets/p1-output-audit-json.json) ·
[밀집 정밀 요약](assets/p1-output-audit-precise.json) ·
[밀집 정밀 JSON Lines](assets/p1-output-audit-precise-json.json) ·
[병렬 대형 레코드](assets/p1-output-audit-wide.json) ·
[병렬 밀집 레코드](assets/p1-output-audit-dense.json) ·
[복합 Markdown 원문 범위](assets/p1-output-audit-references.json)

```sh
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR count
node docs/benchmarks/assets/json-record-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR wide
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR dense
node docs/benchmarks/assets/2026-12-04-input-regions/reference-regions.mjs BASELINE CANDIDATE RESOURCE_DIR WASM_PACKAGE 0
```
