# Exact·Broad의 복구 및 정밀 검색

기준은 `442d50f32489b30dbf8f3ac417daac41b6aab0be`입니다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0 native release와 Node.js 26.11.1에서 후보와 기준 모두
[같은 형태·문형 자원](2026-12-03-default-resource-profile.md)을 사용했습니다.

Exact Fuzzy와 Exact Fuzzy+Precise의 NFC·NFD 입력에서 독립된 `아니다면`은
반환됐고 앞 어절에 붙은 같은 표면은 제외됐습니다. 같은 용언 활용형의 독립 어절 2개는
Exact+Precise가, 어절 안의 1개까지 포함한 범위는 Broad+Precise가 찾았습니다.
이 네 가지 옵션은 기준판에서 컴파일 오류였습니다. Broad Fuzzy는 어절 경계가
필요하다는 컴파일 오류를 반환합니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-advanced-modes -- \
  node docs/benchmarks/assets/2026-12-03-advanced-modes/measure.mjs \
  BASELINE/target/release/kfind target/release/kfind DATA_DIR
```

스크립트는 새 조합의 전체 반환 범위와 오류를 검사하고 공통 Smart 옵션의
JSONL 전체를 대조합니다. 테스트 입력과 해시는 스크립트가 재현합니다.
Raw의 Smart 정책별 `--count`를 새 프로세스에서 예열 1회 후 양쪽 순서를 교대로
바꿔 5회 측정했습니다.

| 정책 | 중앙값 ms 기준 → 후보 |
| --- | ---: |
| Smart | 70.07 → 69.94 |
| Smart Fuzzy | 94.71 → 98.98 |
| Smart Precise | 103.51 → 104.34 |
| Smart Fuzzy+Precise | 135.78 → 141.30 |

복구를 켠 두 공통 조합에서 4.1–4.5% 더 긴 시간이 관측됐습니다.
Exact의 추가 어절 경계 검사는 복구 후보의 원문 범위에 적용됩니다.
