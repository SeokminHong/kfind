# 페이저 일치 경계의 표시 열

Apple M1 Max와 macOS 26.6.2, Rust 1.97.0, Python 3.14 및
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.
기준 `755a9cb239af3e1d90d747668a174e0e76bd3b99`와 후보
`6754b87950ecf355b60d311c4f0f3f5f2f528004`를 릴리스로 빌드했습니다.

가상 터미널을 100열 × 25행으로 열고 중앙에 한글 일치가 있는 Raw 단일 행을
검색했습니다. 두 빌드에서 alternate screen 진입, 일치 표면형 표시와 `q` 종료를
확인했습니다. 각 빌드를 한 번 예열한 뒤 순서를 교대로 바꾸어 다섯 번 실행했습니다.

| 입력 바이트 | 첫 일치 표시 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| ---: | ---: | ---: |
| 4,194,332 | 213.06 → 212.66 | 103.81 → 72.13 |
| 16,777,244 | 683.65 → 667.70 | 278.69 → 150.58 |

짧은 레코드의 표시 열 검증에는 한글, 탭, 비 UTF-8 바이트와 UTF-8 문자 내부
경계를 포함했습니다. 대형 레코드에서 남은 RSS에는 검색기의 입력, 결과 원문과
페이저에 전달하는 텍스트가 포함됩니다.
[입력 해시와 실행별 관측](assets/pager-source-columns.json)

```sh
scripts/benchmark-run.sh run --name pager-source-columns -- \
  python3 docs/benchmarks/assets/pager-source-columns.py BASELINE CANDIDATE RESOURCE_DIR
```
