# 표현 구분자와 밀집 입력의 요약 검색

기준 main `7c6dad9a3da3182854af65b0c51e4ee7c6c53762`와 후보 코드
`0fabd28b0137ad2e487bbadeeb5a0cf1debd0cd2`를 릴리스로 빌드했습니다.
Apple M1 Max, macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1과
[지역 입력 평가의 고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.
성능은 빌드마다 한 번 예열하고 번갈아 다섯 번 새 프로세스를 실행한 중앙값입니다.

## 표현 범위와 원문 좌표

`n:사용자 v:검증하다 --max-gap 1`로 닫히지 않은 백틱 뒤의 독립 주석,
CRLF 변형, 백틱과 물결표 코드 펜스를 검사했습니다. 닫히지 않은 백틱 앞부분은
뒤 주석의 형태 판단과 관계없는 문단입니다. 후보는 두 문단에서 주석 일치를
회수했고, 물결표 코드 영역 안의 잘못된 복합 일치를 제거했습니다. 채점은 복합
일치 단위로 하며 두 atom의 정확한 핵심 바이트 범위를 비교합니다.

| 빌드 | Raw TP/FP/TN/FN | 정밀도·재현율·F1 | Contract-adjusted TP/FP/TN/FN | 정밀도·재현율·F1 |
| --- | --- | --- | --- | --- |
| 기준 | 2 / 1 / 1 / 2 | 66.67 / 50.00 / 57.14% | 2 / 1 / 1 / 2 | 66.67 / 50.00 / 57.14% |
| 후보 | 4 / 0 / 2 / 0 | 100 / 100 / 100% | 4 / 0 / 2 / 0 | 100 / 100 / 100% |

계약 재분류는 0건입니다. 표시가 없는 `사용자\n검증했다.`에서 확장자에 따라
줄을 연결하던 Auto 동작을 통일했습니다. 같은 조건의 강조 문단에는 줄을 넘어
이어지는 일치 한 개를 유지했습니다.

코드 펜스와 주석이 반복되는 1,980,000바이트 입력은 두 빌드에서 일치 30,000개를
확인했습니다. count 시간은 687.30 → 665.68 ms, 최대 RSS는 67.47 → 67.50 MiB였습니다.
[구분자 평가와 실행별 관측](assets/2026-12-04-local-delimiters/observations.json)

## 밀집 단일 행

한 문장이 반복되는 33,554,412바이트를 stdin으로 읽었습니다. 실제 읽기 바이트는
하위 프로세스가 입력을 읽은 뒤 stdin 파일 디스크립터의 위치로 측정했습니다.
Raw count는 두 빌드가 같은 한 줄을 반환했습니다. Text quiet의 기준은 표현 제한
진단과 종료 코드 2를 반환했습니다.

| 경로 | 실제 읽기 (바이트) | 전체 시간 (ms) | 최대 RSS (MiB) | 종료 코드 |
| --- | ---: | ---: | ---: | ---: |
| Raw quiet | 33,554,412 → 73,728 | 1,236.50 → 53.07 | 101.03 → 63.36 | 0 → 0 |
| Auto quiet | 33,554,412 → 73,728 | 1,359.30 → 52.13 | 100.98 → 63.41 | 0 → 0 |
| Text quiet | 33,554,412 → 73,728 | 224.31 → 54.60 | 101.22 → 64.02 | 2 → 0 |
| Raw count | 33,554,412 → 33,554,412 | 5,442.57 → 55.29 | 101.09 → 63.47 | 0 → 0 |

Raw count는 이미 집계한 물리적 줄에서도 뒤 입력을 읽어 줄 끝과 NUL을 확인합니다.
Text와 Auto의 밀집 count에서 독립 경계를 확인할 수 없는 구간은 보류됩니다.
[입력 해시와 실행별 관측](assets/2026-12-04-local-delimiters/dense-quiet.json)

형태 검증에서 탈락하는 앵커가 반복되는 Raw count는 기준 코드
`269991d2103d93aa6ca4f9bc5fe2ae799316cca1`과 후보 코드
`a76703ee96b1ee2128ef2ef087437c8b75035dc4`를 비교했습니다. 두 빌드 모두 입력 전체를 읽었고, 일치 0건과
종료 코드 1을 반환했습니다.

| 실제 읽기 (바이트) | 전체 시간 (ms) | 최대 RSS (MiB) |
| ---: | ---: | ---: |
| 16,777,215 | 2,355.80 → 1,802.59 | 84.36 → 63.00 |
| 33,554,430 | 4,737.39 → 3,590.53 | 100.41 → 62.97 |

[음성 입력 해시와 실행별 관측](assets/2026-12-04-local-delimiters/rejected-anchors.json)

## 입력 경로와 회귀

[복합 Markdown](2026-12-04-input-regions.md)의 46,001개 핵심·어절·조각 범위를
Native 파일, Native stdin, Node.js WASM 문자열에서 비교했습니다. Node.js에서는
확장자 힌트가 있는 입력과 힌트가 없는 입력을 각각 검색해 UTF-16 좌표를 절대 UTF-8
범위로 환산했습니다. 네 배열의 해시와 표현 완료 상태가 같았습니다.
[입력, 자원 및 범위 관측](assets/2026-12-04-local-delimiters/references.json)

고정 평가 8,272건, 독립 두벌식 2,622건, 자연 교정 66건의 반환 범위와 품질 지표는
이전 검증과 일치했습니다.
[전체 반환 해시와 품질 지표](assets/2026-12-04-local-delimiters/final-quality.json)

## 재현

```sh
node docs/benchmarks/assets/2026-12-04-local-delimiters/measure.mjs BASELINE CANDIDATE RESOURCES
python3 docs/benchmarks/assets/2026-12-04-local-delimiters/dense_quiet.py BASELINE CANDIDATE RESOURCES
python3 docs/benchmarks/assets/2026-12-04-local-delimiters/rejected_anchors.py BASELINE CANDIDATE RESOURCES
node docs/benchmarks/assets/2026-12-04-input-regions/reference-regions.mjs P1506_MAIN CANDIDATE RESOURCES PACKAGE
```
