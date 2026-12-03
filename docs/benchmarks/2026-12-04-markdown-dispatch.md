# Markdown 영역 방문 코드의 WASM 크기

줄 주석과 Markdown 영역 방문은 매처가 사용하는 출력 콜백의 구체 타입과 무관하게 같은 파서 구현을 사용한다. Core Node WASM에서 콜백 타입별 복제를 제거하기 전후의 빌드를 비교했다. 기준은 `f9c125da170cd4f2d7345fe73b92a8bd29ff3dae`, 후보는 이 보고서와 함께 반영한 코드다. macOS 26.6.2와 M1 Max, rustc 1.97.0, Node.js 26.11.1, wasm-pack 0.15.0을 사용했다. 두 빌드의 옵션은 `--target nodejs --release -- --locked --no-default-features --features kfind/contextual-evidence,kfind/robust`로 동일했다.

Core WASM은 6,592,641→4,020,518바이트(-39.0%)였다. SHA-256은 기준 `4c610fd1f5ba98d990405ae6410c00f79abb396e3b0190df6a6349aa2073c012`, 후보 `792a13b822cf9d8e4099df8aa1f448799765731831073d7e3d512fe1f2d78398`다.

| 작업 | 기준(ms) | 후보(ms) |
| --- | ---: | ---: |
| Node 로더 초기 평가 | 8.25 | 5.90 |
| 검색 자원 적재 | 213.43 | 215.43 |
| Raw 일반 | 23.37 | 23.38 |
| Raw 상세 | 41.20 | 45.51 |
| Markdown Auto 일반 | 76.51 | 76.88 |
| Markdown Auto 상세 | 99.47 | 102.97 |
| 주석 일반 | 33.53 | 33.96 |
| 주석 상세 | 54.32 | 55.99 |

새 프로세스에서 실행 순서를 교대로 바꿨다. 최초 프로세스 쌍을 예열로 사용하고 이후 5쌍을 측정했다. 각 프로세스 안에서 작업별 예열 1회 뒤 5번 실행했다. 표에는 프로세스별 중앙값의 중앙값을 적었다. 각 검색의 반환 2,500건과 전체 출력의 SHA-256이 빌드 사이에서 일치했다. Raw 상세의 시간은 +10.5%였다. 양쪽 모두 자원 적재 직후와 모든 검색 및 해제 이후 WASM 선형 메모리는 65,798,144바이트였다.

```sh
node docs/benchmarks/assets/2026-12-04-markdown-dispatch/measure.mjs \
  NODE_WASM_BUILD RESOURCE_DIRECTORY
```

[원래 측정값](assets/2026-12-04-markdown-dispatch/observations.jsonl)
