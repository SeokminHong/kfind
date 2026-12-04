# 검증 한도에 도달한 Raw Precise count의 작업 메모리

기준 코드 `6671c8c5d30eea5468aa5c0f29d530c463e9a389`는
[후보를 한 건씩 정밀 검증하는 실행](2026-12-04-precise-candidate-stream.md)입니다.
후보 코드는 `a510d20190ad11c9bd695f3a69f0d26c7eb05cbf`입니다. 두 실행 파일은
`cargo build --locked --release -p kfind-cli`로 빌드했습니다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1과
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

선행 측정과 같은 36바이트 구간을 줄바꿈 없이 반복했습니다. 파일에서
`n:사용자 v:검증하다`를 `--raw --precise --count`로 검색했습니다.
8·16 MiB는 빌드마다 한 번 예열하고 순서를 번갈아 다섯 번 실행한 중앙값입니다.
64·256 MiB는 빌드당 한 번 실행했습니다. 모든 실행은 일치 1줄,
`verification-limit` 진단과 종료 코드 2를 반환했습니다.

| 입력 (MiB) | 입력 (바이트) | 전체 시간 (ms) | 최대 RSS (MiB) |
| ---: | ---: | ---: | ---: |
| 8 | 8,388,576 | 1,891.30 → 1,608.54 | 91.67 → 83.80 |
| 16 | 16,777,188 | 3,762.44 → 3,146.98 | 99.77 → 83.91 |
| 64 | 67,108,860 | 15,135.25 → 12,704.20 | 147.70 → 83.86 |
| 256 | 268,435,440 | 63,457.76 → 50,938.09 | 339.80 → 83.84 |

![밀집 Raw Precise count의 입력 크기별 최대 RSS](assets/settled-precision-rss.svg)

가로축은 입력 크기, 세로축은 최대 RSS입니다. 파란색은 기준, 주황색은
검증 상태를 위치별로 집계하는 후보입니다. RSS에는 실행 파일, 공유 리소스와
작업 버퍼가 들어 있습니다. 출력이 필요한 검색과 복구를 켠 검색은 각각의
원문 및 후보 보존 경로를 사용합니다.

같은 후보와 질의에서 한 번 예열한 뒤 빈 stdin을 읽은 다섯 번의 최대 RSS 중앙값은
Raw 62.63 MiB, Raw Precise 81.28 MiB였습니다. 이 실행에는 프로세스와
리소스 적재, 질의 준비 비용이 포함됩니다. 밀집 256 MiB 실행은 빈 Precise 실행보다
최대 RSS가 2.56 MiB 높았습니다. 리소스별 보존량은 별도의 할당 계측이 필요합니다.

후보 양쪽에 분석 한도에 필요한 원문을 확보한 경우, 검사한 시작점의 진단을
보관하면서 디코딩 버퍼에서 앞 원문을 해제합니다. 물리적 줄이 끝나기 전에는
집계와 검증 상태를 임시로 유지합니다. 줄 내부의 NUL에서 멈춘 경우와 줄이 끝난 뒤
NUL에서 멈춘 경우의 일치 줄 수, 진단과 종료 코드를 각각 확인했습니다.

[입력 SHA-256과 개별 관측](assets/settled-precision.json)

## 검색 범위 회귀

고정 자료의 Smart와 Fuzzy + Precise 8,272건에 Precise 4,136건을 추가해
12,408개 검색을 감사 기준 `755a9cb239af3e1d90d747668a174e0e76bd3b99`과
비교했습니다. 전체 일치 범위의 해시, 검증 미완료 건수, 원래 정답과 계약 보정
지표가 일치했습니다. 독립 두벌식의 오류 2,610건과 정상 입력 12건, 공개 소스의
자연 교정 66건도 일치 범위와 평가 결과가 같았습니다.
[품질·범위 해시](assets/settled-precision-quality.json)

지역을 둘러싼 평문, 마크업, 주석을 교체한 5,040개 비교에서 원래 영역의 범위가
일치했습니다. 복합 Markdown의 46,001개 범위는 파일, stdin, 형식 힌트 유무를
달리한 Node WASM 메모리 입력에서 UTF-8 절대 좌표와 조각이 일치했습니다.
[지역 입력 검증](assets/settled-precision-regions.json)

## 전체 줄 출력의 대조

같은 환경에서 256 MiB 희소 단일 행을 `n:사용자`로 검색하고 색상 없이
전체 줄을 출력했습니다. 기준은 `755a9cb239af3e1d90d747668a174e0e76bd3b99`,
후보는 `a510d20190ad11c9bd695f3a69f0d26c7eb05cbf`입니다.
각 조건을 한 번 실행했으며, 모든 출력의 268,435,456바이트와 원문 SHA-256이
일치했습니다.

| 범위 | 첫 출력 (ms) | 최대 RSS (MiB) | 종료 코드 | 진단 |
| --- | ---: | ---: | ---: | --- |
| Raw | 222.85 → 204.55 | 732.06 → 732.14 | 0 | 없음 |
| Auto | 5,185.13 → 4,991.16 | 582.41 → 582.44 | 2 | `presentation-limit` |

Raw 출력은 검색기의 물리적 줄 버퍼와 레코드가 소유한 원문을 보존합니다.
Auto의 로컬 표현 검사는 긴 줄에서 확인하지 못한 배치 경계에 진단을 남깁니다.
[전체 줄 출력의 원시 관측](assets/plain-line-output-audit.json)

## 재현

```sh
scripts/benchmark-run.sh run --name settled-precision -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR settled
```

```sh
scripts/benchmark-run.sh run --name plain-line-contract -- \
  node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR
```
