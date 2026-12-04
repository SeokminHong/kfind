# 복합 Precise 상세 출력의 후보 검증

원문 임시 저장을 적용한 빌드 c79d42143f2b950514634d2a2b5e2cbc20f25910와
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

```sh
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR
```
