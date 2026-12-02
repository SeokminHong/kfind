# 다른 원문 위치의 복구 형태 검증

형태 검증은 같은 matcher와 같은 편집 후 입력에서 재사용할 수 있습니다. 서로 다른 원문
분석 창에서 복구를 시도하면 한 검색 호출에서 최대 64개의 편집 결과를 비교합니다. 반복
어절에는 기존 재사용을 적용합니다. 원문 경쟁, 편집의 적용 여부, 원문 좌표와 문맥 정밀은
각 위치에서 계산합니다.

## 비반복 원문과 반복 어절

기준은 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보는
`c7857b5d4c7cdddc4683ed5f59b1b3daf2045ad7`입니다. 95,744바이트 위키백과의 `하다`
질의를 추적한 한 실행에서 복구 앵커 3,704건, 편집 검증 787회와 편집 후 입력 547종을
관측했습니다. 원문 창까지 포함하면 서로 다른 검증 입력은 722종이었습니다.

Apple M1 Max, macOS 26.6.2와 Rust 1.97.0 release에서 독립 프로세스 예열 1회 뒤
두 실행 순서를 교대하며 5회 측정했습니다. 검색 합계와 검색 p95의 중앙값입니다.

| 입력 | 프로세스별 작업 | Exploratory 합계 기준 / 후보 ms | p95 기준 / 후보 ms |
| --- | ---: | ---: | ---: |
| 비반복 위키백과 `하다` | 100 | 1,815.664 / 1,670.812 | 18.690 / 17.183 |
| `아니다면` 4,200회 반복 | 21 | 1,507.313 / 1,501.918 | 73.733 / 72.365 |
| 고정 KSL | 500 | 16.568 / 16.529 | 0.083 / 0.082 |

비반복 원문의 검색 합계는 8.0% 감소했습니다. 같은 실행의 최대 RSS 중앙값은
66,338,816→66,125,824바이트였습니다. KSL의 컴파일·검색 합계 중앙값은
111.180→111.346 ms였습니다. 반복 원문에서 기존 재사용을 단일 캐시로 교체한 실험은
1,492→1,859 ms로 느려졌습니다. 채택한 구조는 반복 어절의 기존 재사용을 적용합니다.
Off와 Conservative는 각각 기존 진입점을 사용하며, 각 프로필의 전체 관측을 첨부합니다.

고정 KSL 500건, GSD 자연 오류 158건, 독립 보류·train/dev·통제·자모 보류 112건을
Conservative·Exploratory·Syntax·Frame 3,080회 실행에서 대조했습니다. 전체 원문 범위,
편집 규칙, 편집 문자열과 진단이 일치했습니다. 기본 Matcher·Rust facade 테스트도 실행했습니다.
[원시 관측](assets/performance-20-recovery-verification.tar.gz)

## 재현

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml \
  --bin search-workload --bin morph-benchmark-runner
/usr/bin/time -l "$search_workload" inflection smart explicit exploratory off < "$workload"
"$runner" robustness full-pos exploratory "$fixture" "$results"
```

자연 원문의 `workload` SHA-256은 `af61fd493210b1d9e534d2f83c30d8cae78902294e699af64f22edf03d78bfd4`,
반복 입력은 `8b1c4e682aa9e0f7c823ff80801352ec66d31386d41dee9508d894624e913e91`입니다.
두 실행에 동일한 Full POS·Component를 사용했습니다. 상세 fixture 비교에는 동일한 보강 용언을
추가하고 Frame에서 KFPF1을 적재했습니다. 원시 관측 SHA-256은
`d1141052de61505bd18e983e6f09fc87d24c633a8d13d0974a369adde734a176`입니다.
