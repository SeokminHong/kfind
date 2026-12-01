# 관형절과 명사구 범위 구성

기준은 5eb0cfb0e14cb7643fedb5191400b5bb2cf137e7,
후보는 78fd1e46e1da4686ba33e1f060679af2e8837bde다.
같은 형태 경로를 요구하는 관계를 모아 명사구와 관형절 범위를 구성했다.
관형격 명사구가 목적어이면 격조사가 붙은 머리의 확장 범위를 사용한다.
본용언과 보조 용언의 연결을 선택하면 본용언의 논항 범위가 관형형으로
끝나는 복합 서술어에 포함된다. 이를 회귀 문장의 실제 그래프에서 확인했다.
겹치는 수식 범위의 모든 조합을 전개하지 않고, 서로 다른 머리 후보와
경쟁 때문에 결정하지 못한 논항 범위를 보존한다.

| 관형절 범위를 구성하는 증거 | 머리 일치 / 32 | 머리·시작점 동시 일치 / 32 | 머리 일치 중 부족/초과 |
| --- | ---: | ---: | ---: |
| 직접 격과 체언 수식 | 25 | 7 | 18/0 |
| 인접 부사 포함 | 25 | 9 | 16/0 |
| 부사격 및 무표지 체언까지 포함 | 25 | 14 | 4/7 |
| 양립하는 형태 경로의 직접 귀속 | 25 | 6 | 19/0 |

머리와 어절 좌표가 같은 대체 형태 경로는 한 번 센다. 표의 각 행은
동일한 관형절 32곳에 대한 위치 일치율이다. 이 자료에서는 모든 대체
범위의 음성을 주석하지 않았다. 표에 계약 보정은 없고 검토는 0건이다.
GSD 원문 전체 107문장의 기존 역할과 관계 출력, 그리고 NFC·NFD의
관형절 구성 결과가 각각 214관측에서 동일했다.

양립하는 경로의 구성을 사용하면 위치 정확도가 바로 개선되지는 않는다.
같은 주격을 한 서술어에만 귀속할 수 있는 근거가 부족한 경우 왼쪽
범위를 줄여 기록한다. 부사격이나 무표지 명사구가 관형절 안에 속하는
경우에도 직접 경로가 없어 범위가 짧아진다. 이 선택 방식은 진단에서
제공하며 위치 일치 결과를 검색 범위 제외에 적용하지 않는다.

## 실행 비용

Apple M1 Max, macOS 26.6.2, Rust 1.97.0 release에서 동일 GSD 107문장,
NFC·NFD 214관측을 실행했다. 각 방식은 새 프로세스로 예열 1회,
순서를 교대해 실측 5회 실행했다. 아래 값은 중앙값 [최소, 최대]다.
첫 분석은 첫 관측 지연, p95는 이후 관측의 최근접 순위, 처리량은
관측 지연 합계에서 계산했다. 최대 RSS는 프로세스 전체 값이다.

| 실행 | 첫 분석 µs | p95 µs | 건/s | 최대 RSS MiB |
| --- | ---: | ---: | ---: | ---: |
| 기준 | 1,218.875 [1,195.625, 1,269.375] | 42.500 [42.292, 43.000] | 33,303 [32,861, 33,509] | 40.219 [40.188, 40.250] |
| 후보 기본 진단 | 1,226.792 [1,216.208, 1,282.125] | 43.375 [41.375, 48.250] | 32,295 [31,984, 33,536] | 40.266 [40.156, 40.281] |
| 후보 관형절 진단 | 1,220.667 [1,189.667, 1,321.625] | 50.750 [50.000, 53.167] | 30,376 [28,008, 30,697] | 40.375 [40.281, 40.484] |

선택적 진단의 p95는 후보 기본 진단보다 17.00% 높고 처리량은 5.94%
낮았다. 분석 시간은 형태·관계 탐색과 범위 구성을 포함하며 TSV 출력은
포함하지 않는다. 선택적 구성은 matcher에서 호출하지 않는다.

입력 `local-structure-gsd-source-reserve.tsv`의 SHA-256은
`b0f0c6d4c47d511f1d31d748ec9f1159b8d8758ed54445b15469a3cf0ccc71b2`다.
compact 성분은 [시작 기준과 같은 자원](2026-12-02-contextual-search-baseline.md#재현)이다.

```sh
cargo build --locked --release -p kfind-testkit --bin verify-local-structure
suite=tools/morph-compare
/usr/bin/time -l target/release/verify-local-structure "$component" \
  "$suite/local-structure-gsd-source-reserve.tsv" > "$out/default.tsv"
/usr/bin/time -l target/release/verify-local-structure "$component" \
  "$suite/local-structure-gsd-source-reserve.tsv" \
  --relative-constituents > "$out/projected.tsv"
python3 "$suite/competition/relative_clause_spans.py" \
  "$suite/competition/relative-clause-spans.tsv" \
  "$suite/local-structure-gsd-source-reserve.tsv" "$out/projected.tsv"
```
