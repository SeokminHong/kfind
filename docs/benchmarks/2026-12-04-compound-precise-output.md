# 복합 Precise 상세 출력의 후보 검증

원문 임시 저장을 적용한 빌드 c79d42143f2b950514634d2a2b5e2cbc20f25910과
후보 4c2cc17f346cbeab6375aa7336e8004c2a7fda9d를 비교했다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1 및 [고정 리소스 네 종](2026-12-04-input-regions.md)을 사용했다.
두 빌드는 `cargo build --locked --release -p kfind-cli`로 만들었다.

## 밀집 Raw Precise JSON Lines

`사용자가 입력을 검증했다 `를 반복한 물리적 한 줄에서
`--raw --precise --json -- 'n:사용자 v:검증하다'`를 실행했다. 기준 출력을
한 번 확보한 뒤 두 빌드를 예열하고 순서를 번갈아 다섯 번 측정했다.
시간과 `/usr/bin/time -l` 최대 RSS는 중앙값이다.

| 입력 | 기준 시간 (ms) | 후보 시간 (ms) | 기준 최대 RSS (MiB) | 후보 최대 RSS (MiB) |
| --- | ---: | ---: | ---: | ---: |
| 1 MiB | 2,977.97 | 1,638.31 | 256.48 | 130.89 |
| 8 MiB | 23,057.27 | 12,287.74 | 1,232.91 | 301.77 |

![밀집 Precise 출력의 최대 RSS](assets/compound-precise-output-rss.svg)

8 MiB에서 최대 RSS는 75.5%, 경과 시간은 46.7% 감소했다. 1 MiB 출력
34,659,606바이트와 8 MiB 출력 160,713,398바이트는 각 크기에서 SHA-256까지
일치했다. 양쪽 모두 종료 코드 2였으며 첫 진단은 각각 `verification-limit`,
`limited`였다. 8 MiB의 원문 SHA-256은
`f3e93caa5dfc3bcca3bc2433db766b488ab1b0eb15fcd8703423786b422caf12`이고
출력 SHA-256은 `f869ad25f8efa73c545edda3cfeae74e0f74b115bb78b60c7c9f4099d5b8284b`다.

복구가 비활성인 복합 Precise는 후보를 원문 순서로 검증하고 선택된 경로의
근거를 투영한다. 출력 레코드의 결과 배열은 65,536개까지 수집하며, 8 MiB의
최대 RSS는 160 MiB 목표를 초과한다. 이 비교는 레코드 제한이 적용된 출력의
동등성을 검증한다.

## 표준 검색 회귀

main 5232d34f47fc0f442d9f9e4fe08ecb4a393713d9와 후보를 비교했다.
밀집한 짧은 줄을 가진 파일 여덟 개의 Smart 경로 정렬에서 1,540개 레코드
50,293,593바이트가 일치했다. 작업자 1개의 최대 RSS는 64.81 → 65.39 MiB,
경과 시간은 693.53 → 706.08 ms였다. 작업자 8개의 최대 RSS는
69.63 → 69.56 MiB, 경과 시간은 667.75 → 666.99 ms였다.

희소 단일 행의 1·4·16·64·256 MiB count 대조에서 Raw와 Auto는 한 줄을
집계하고 종료 코드 0을 반환했다. 256 MiB에서 Raw 최대 RSS는
64.48 → 64.50 MiB, Auto는 64.45 → 64.45 MiB였다. 표준 검색 성능 대조도
한 번 예열한 뒤 실행 순서를 번갈아 다섯 번 실행한 중앙값이다.

Canonical 1,000건, Query Matrix 2,604건, Robustness 500건, User Intent
32건에 Smart, Precise, Fuzzy + Precise를 실행했다. 12,408건 모두 CLI JSON
출력과 진단이 같았다. Canonical, Query Matrix와 Robustness는 질의별로
표준 입력을 묶어 검색했고, User Intent는 문서별로 검색했다. 독립
`libhangul` 두벌식 대조는 오류 2,610건과 정상 12건의 범위·채점 보고서가
일치했다. 복합 Markdown의 파일과 표준 입력은 각각 46,001개를 반환했고,
핵심·어절·조각 절대 좌표의 SHA-256
`25388c183bdeba2b7ce529fc751248a8830556170d8a5a621d72beb72dd9e1dc`가 같았다.

```sh
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR dense
node docs/benchmarks/assets/2026-12-04-local-markdown/scale.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-input-regions/reference-regions.mjs BASELINE CANDIDATE RESOURCE_DIR - 0
```
