# 기본 표현 검색의 반환과 비용

기준은 `442d50f32489b30dbf8f3ac417daac41b6aab0be`, 제품 후보는
`34c020fd998467122c8776a0be9ab8b7bdb446e1`입니다. Apple M1 Max, macOS 26.6.2,
Rust 1.97.0의 native release와 Node.js 26.11.1에서 동일한 Full POS
(`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`),
compact component (`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`),
보강 용언 (`c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03`)을
사용했습니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-auto-input -- \
  node docs/benchmarks/assets/2026-12-03-auto-input/measure.mjs \
  BASELINE/target/release/kfind target/release/kfind DATA_DIR BASELINE/specs/matching.md
```

스크립트가 stdin 입력과 해시를 기록합니다. 평문에서 원문 atom 범위 15,000개,
저장소 기술 사양의 Markdown에서 142개, Literal 링크 목적지에서 1개가 같았습니다.
연속 주석의 강조 구간과 줄 경계에 흩어진 명사·용언 질의는 0→1,000개 표현을 찾았습니다.
줄 경계 오탐, Markdown 링크 목적지, 코드 조각 및 일반 기호가 섞인 문장은 별도 회귀로
정확 범위를 확인했습니다.

짝마다 새 프로세스에서 `--count` 또는 `--quiet`을 실행했습니다. 워밍업 1회를
제외하고 실행 순서를 바꿔 5회 측정한 중앙값입니다.

| 입력 | 시간 ms 기준 → 후보 | 최대 RSS MiB 기준 → 후보 |
| --- | ---: | ---: |
| 평문 Auto, 615,000바이트 | 156.64 → 97.08 | 63.13 → 63.48 |
| 평문 Raw | 157.64 → 158.30 | 63.05 → 62.98 |
| 평문 Auto 첫 일치 | 49.82 → 52.04 | 62.89 → 63.39 |
| 기술 사양 Auto, 241,169바이트 | 51.92 → 57.53 | 62.83 → 64.33 |
| 표현형 주석 Auto, 54,000바이트 | 50.27 → 69.25 | 62.38 → 65.28 |
| Literal 링크 목적지, 45바이트 | 8.61 → 8.70 | 8.27 → 8.30 |

새 기본 검색은 디코딩한 원문을 사용합니다. 표현 형식을 인식하면 형식 처리에서 얻은
결과를 원문 결과와 병합할 때까지 보존합니다. Raw의 줄 단위 파일 검색은 기존 스트리밍
경로를 유지합니다.
