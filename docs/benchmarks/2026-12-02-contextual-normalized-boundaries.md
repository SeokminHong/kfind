# 분해 한글의 원문 좌표 변환 비용

기준 `d6dbe20c`와 후보 `03406d89`를 비교했다. 기준의 실행
산출물은 Rust 소스가 같은 `1508f1a9`에서 빌드했다. 후보는
현대 한글 정준 분해와 동일 스칼라로 정렬되는 창의 좌표를 한 번
순회해 계산한다. 정렬할 수 없는 창에는 접두 범위 검사를 적용한다.
생성한 분해·혼합 한글과 일반 Unicode에서 접두 범위 계산과 결과를
대조했다.

Apple M1 Max, macOS 26.6.2, Rust 1.97.0 release, Node
26.11.1, wasm-pack 0.15.0에서 실행했다. 새 프로세스 예열 1회
뒤 순서를 교대해 실측 5회 실행했다. p95는 첫 전체 반환 뒤 21회의
최근접 순위이며 표는 중앙값 [최소, 최대]다. WASM Smart에는 Core를
사용했다. Rust 두 모드는 같은 바이너리에서 실행했다.

| 원문 | 실행 | 정상 p95 기준 → 후보 ms |
| --- | --- | ---: |
| 비반복 NFD, 정밀 245범위 | Rust | 66.127 [62.359, 66.578] → 58.099 [57.430, 59.049] |
| 비반복 NFD, 정밀 245범위 | WASM | 84.344 [81.166, 84.849] → 74.296 [71.837, 74.671] |
| 비반복 NFC, 정밀 245범위 | Rust | 21.777 [20.461, 22.556] → 21.303 [19.702, 23.018] |
| 비반복 NFC, 정밀 245범위 | WASM | 29.826 [29.589, 30.765] → 29.192 [28.435, 31.207] |
| 비반복 NFD, Smart 245범위 | Rust | 50.759 [49.352, 52.712] → 50.110 [48.981, 198.884] |
| 비반복 NFD, Smart 245범위 | WASM | 66.173 [65.693, 69.003] → 65.320 [64.468, 67.833] |
| 반복 NFD, 정밀 182범위 | Rust | 3.494 [3.464, 3.618] → 3.410 [3.324, 3.651] |
| 반복 NFD, 정밀 182범위 | WASM | 9.164 [8.297, 13.270] → 8.672 [8.087, 9.030] |

128 KiB NFC 원문을 NFD로 변환한 비반복 입력에서 기본 결과
정밀 p95 중앙값이 Rust 12.14%, WASM 11.91% 감소했다.
첫 전체 반환은 각각 66.308→56.769 ms, 135.277→125.832 ms다.
같은 입력의 엔진 초기화는 42.832→42.758 ms, 219.367→220.940 ms,
문형 초기화는 10.832→10.935 ms, 16.315→16.629 ms였다.
최대 RSS 중앙값은 각각 85.578→85.391 MiB, 274.938→274.859 MiB다.
Core WASM은 2,555,767→2,555,875바이트, Contextual은
2,685,327→2,685,423바이트였다.

| 산출물 | SHA-256 |
| --- | --- |
| 비반복 NFD | `611d4dd07e0263764d985a2056bc12fd55b0a055511560a6a0dfede586e4afe9` |
| 반복 NFD | `4fa717e950a0539a865c6adec6928a13dbc5d7e3b7532718e1e61e6973fa3379` |
| 후보 Core WASM | `20efcb9b8da9a0f357b9d9b0bd136af8a1158623b655bfc23f4312dfe1c9a062` |
| 후보 Contextual WASM | `1e5ed882faee7576e84a5790d4a888f7927fa8a86148ad494fa2569c6af6381b` |

```sh
node -e 'process.stdout.write(require("node:fs").readFileSync(process.argv[1], "utf8").normalize("NFD"))' "$nfc" > "$nfd"
scripts/build-wasm-profiles.sh core
scripts/build-wasm-profiles.sh contextual
cargo test --locked -p kfind-matcher --features contextual-evidence window::tests
```

[NFC 입력 및 정밀 검색 실행 명령](2026-12-02-contextual-output-levels.md#입력과-재현)
