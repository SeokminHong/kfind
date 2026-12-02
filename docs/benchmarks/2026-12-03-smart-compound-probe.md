# Smart 합성 용언의 성분 경로 확인 비용

합성 용언 안에서 질의 용언의 성분 경로를 찾는 검사는 어절 전체의 형태 증거를
구성했다. 100 KiB 한국어 위키백과 원문에서 `하다`를 찾는 Native 표본에서 이 검사
호출이 검색 스택의 약 27%에 나타났다. `TokenEvidence::collect`와
`CommonPathFacts::collect`의 최상위 표본은 각각 175개와 154개였다.

후보는 동일한 격자와 노드 한도로 판정에 필요한 합성 용언 경로를 계산한다. 성분의
범위·품사·출처와 어절 전체의 수식언 경합을 기존 기준으로 확인한다. 다른 체언 증거,
수사 경로와 단위 목록은 이 검사에서 구성하지 않는다.

## Native 전체 문서

기준 `7e7188439c5c060b54f08854ad764d2b9c387d86`과 후보
`2ddb20a3b1892e1d775b9218666c4b613b15e7f6`을 Apple M1 Max,
macOS 26.6.2 (25G83), Rust·Cargo 1.97.0 release로 비교했다. 같은 자원과 원문에서
새 프로세스를 예열 1회 뒤 교대 5회 측정했다. 프로세스마다 질의 하나를 컴파일하고
전체 검색을 120회 실행했다. 표는 첫 검색을 분리한 뒤 구한 정상 상태의 프로세스별
통계 중앙값 [최솟값, 최댓값]이다.

| 지표 | 기준 ms | 후보 ms |
| --- | ---: | ---: |
| 전체 검색 p50 | 9.410 [9.392, 9.554] | 7.803 [7.776, 8.629] |
| 전체 검색 p95 | 9.545 [9.463, 10.310] | 8.777 [8.095, 8.919] |
| 초기화 | 36.009 | 36.804 |

전체 검색 p50은 17.1%, p95는 8.0% 줄었다. 양쪽 모두 원문 범위 117개를
반환했다. 비교한 Native 실행기는 5,473,568→5,476,480바이트였다.
[원시 관측](assets/performance-20-smart-compound-probe.jsonl.gz)

고정 UD 71,941행, Canonical 명시·자동 품사 각 1,000건, query matrix 2,604건과
hard-negative 45건을 NFC·NFD로 실행했다. 총 153,180개 질의·원문 쌍의 전체·핵심 범위,
질의 출처, 선택한 경로, 규칙 근거와 구조 검증 미완료 표시는 모두 같았다.
사례별 출력 체크섬 묶음은 양쪽 모두
`9b34b03000234ac66680b8e2845ffac0ca8657bca349a728de868dcd2a281982`다.

## 재현

기준과 후보에서 다음과 같이 기존 실행기를 빌드한다.
`KFIND_FULL_POS_LEXICON`과 `KFIND_COMPONENT_RESOURCE`에는 동일한 파일을 지정한다.

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload
scripts/benchmark-run.sh run --name smart-compound-profile -- \
  python3 tools/morph-compare/workflows/profile_native.py "$baseline" \
  site/public/playground/korean-wikipedia-20231101-ko-1mib.txt "$profile" --mode off
jq '.schedule |= .[:120]' "$profile/workload.json" > "$input"
scripts/benchmark-run.sh run --name smart-compound-workload -- \
  /usr/bin/time -l "$runner" inflection smart explicit off off < "$input" > "$result"
```

실행 입력 SHA-256은 `cc13970e6d8bb673f599d915f8f4f5f89e25f7b537e7a1af1e785aa43ed52f85`다.
Full POS와 component의 SHA-256은
`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`과
`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`이다.
원시 관측 SHA-256은 `f2757c9cb7d3054abce44f1c221890f43fdc09ed8ef01035f340eebcc1f90675`다.
