# 분해 한글의 원문 경계 처리

현대 한글의 NFC 음절과 NFD 초성·중성·종성은 토큰 문자다. 원문 경계 판정은
이 범위를 직접 확인하고 다른 Unicode 문자에는 기존 분류를 적용한다.

## 영화 리뷰와 자연 목적어 표본

기준 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보
`701dac363528bb756a6c5cb9e21a8e9a406f08a2`를 비교했다. 독립 영화 리뷰 및 자연
목적어의 1,408개 고정 작업은 NFC·NFD 각 704개다. 기존 작업 순서를 유지해 7,240회
검색했다. 프로세스마다 1,408개의 matcher를 첫 등장 시 컴파일하고 다시 등장할 때
재사용했다. 같은 Full POS·KFC를 로드하고 Frame에서 KFPF1을 추가했다.

Apple M1 Max, RAM 32 GiB, macOS 26.6.2 (25G83) 및 Rust·Cargo 1.97.0 release에서
독립 프로세스 1회 예열 뒤 두 실행본의 순서를 교대하며 5회 측정했다. 검색 합계와
각 프로세스 p95의 중앙값이다.

| 정책 | NFC 검색 합계 기준 / 후보 ms | NFD 검색 합계 기준 / 후보 ms | 전체 검색 p95 기준 / 후보 µs |
| --- | ---: | ---: | ---: |
| Smart | 61.235 / 59.121 | 146.990 / 107.977 | 99.292 / 76.459 |
| Syntax | 72.155 / 72.288 | 158.548 / 120.919 | 105.209 / 79.375 |
| Frame | 94.888 / 90.114 | 181.632 / 138.363 | 123.334 / 101.167 |

NFD의 검색 합계 중앙값은 Smart 26.5%, Syntax 23.7%, Frame 23.8% 감소했다.
질의 컴파일과 결과 처리를 포함한 전체 합계는 Smart 306.758→265.761 ms,
Syntax 326.213→291.328 ms, Frame 374.633→326.755 ms였다.

기준 실행의 Frame 스택 표본에서 일반 Unicode 알파벳 조회가 360회 관측됐다.
토큰과 인접 어절 경계 순회가 해당 조회를 호출했다. 이 개선은 공통 경계 처리에 적용된다.
세 정책의 고정 작업에서 전체 범위와 구조 진단이 일치했다. 기존 Unicode 분류와
한글 자모 블록 및 인접 경계를 전수 대조했고, 하위 matcher 테스트를 통과했다.
[원시 관측](assets/performance-20-nfd-token-boundary.tar.gz)

## 재현

[문맥 경쟁 평가](2026-12-02-contextual-grammar-competition-final.md)의 영화 리뷰 및 자연
목적어 작업을 파일 순서대로 연결한다. `search-workload` 입력에서 같은 원문을 공유하고
작업을 처음부터 반복하다 7,240회에서 끝낸다. 두 checkout에서 다음 명령을 실행한다.

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload
scripts/benchmark-run.sh run --name nfd-token-boundary -- \
  /usr/bin/time -l "$runner" inflection smart explicit off "$precision" \
  < "$workload" > "$results" 2> "$time_log"
```

- 실행 입력 SHA-256 `2783d9a1594b6fc3e899d2f82863008bd7b6b999372694ba5687a3cc434ab2ed`
- Full POS SHA-256 `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`
- Component SHA-256 `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`
- KFPF1 SHA-256 `3416d1f17761dc0d8a5c8215dc0890257553b73abcefbd5af3959173f13b4e83`
- 원시 관측 SHA-256 `25d7d7b2d905bff1495c8f0f95600f78262a2a4beca634e4e56fd802b3d24e84`
