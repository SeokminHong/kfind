# 준비된 검색 매처의 정책과 비용

기준선은 `808abf481b9e9072b4c81c6f8cc856d480b2d30a`, 후보는
`4834617c1d61ec0998a48ed2e1904e83a2829f78`이다. 기준선에서 `adj:아니다`를
`fuzzy: true, precise: true`로 컴파일하고 `답이 아니다면 고친다.`를 검색하면
`search()`는 복구된 `아니다면`을 반환하고 `findAll()`은 빈 배열을 반환한다.
후보의 공통 매처에서는 같은 정책으로 전체·제한 수집과 Rust 순회를 실행한다.
복구가 필요한 첫 일치와 주석 속에서 분리된 원문 조각을 회귀 검사에 포함했다.

## 측정 조건

MacBookPro18,2, arm64, 32 GiB, macOS 26.6.2에서 Rust 1.97.0, wasm-pack 0.15.0,
Node.js v26.11.1로 실행했다. 각 커밋의 `scripts/build-npm-package.sh`로
릴리스 WASM을 빌드하고 양쪽에 같은 자원을 지정했다.

| 자원 | SHA-256 |
| --- | --- |
| Compact component | `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01` |
| 보강 용언 | `c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03` |
| 기준선 Node WASM | `6ae21a3afa2a16cab7a6a612c232fcbf3725ad4fa580bba5cf04b9ec1d9cf2d0` |
| 후보 Node WASM | `ef7b590929a5171e76f5777f5e139ae8d245fd832514158317f5d3901b6001ec` |

```sh
# 각 worktree에서 같은 component / Full POS 자원으로 실행
KFIND_COMPONENT_RESOURCE_DIR="$component_dir" \
KFIND_FULL_POS_RESOURCE_DIR="$full_pos_dir" scripts/build-npm-package.sh

scripts/benchmark-run.sh run --name kfind-20-api-policy -- \
  node docs/benchmarks/assets/2026-12-03-prepared-search-policy/measure.mjs \
  "$baseline/packages/kfind" "$candidate/packages/kfind"
```

순서를 교대로 바꿔 각 빌드를 새 프로세스 5개에서 실행했다. 각 workload는 엔진
초기화 뒤 준비·검색 1회로 워밍업하고, 질의 컴파일과 해제 30회 및 준비된 매처로
전체 검색 10회의 회당 평균을 구했다. 첫 리소스 적재 시간은 워밍업에 포함된다.

## 전체 반환

| 입력 | UTF-8 바이트 | 입력 SHA-256 | 일치 수 | 전체 결과 JSON SHA-256 |
| --- | ---: | --- | ---: | --- |
| Smart 복합 질의 | 21,760 | `5e02cf70188a42fb0c46f8cf832f5003fec973d22adfea9d747ba74dacb6c390` | 256 | `803bda89918168f22ff0efe1cc7a36bd87e484ccbe74a3d3dbda555dea5cb264` |
| 주석의 Fuzzy + Precise | 6,480 | `c96ca079a17bc972020fc45e7fddde9a84f45940cbd14a90a49f9f8fa6aea7a8` | 160 | `4d5bc6745e1be9c66746b4f205fc03cc9a20e26a9369ea7f8207275041550575` |

두 빌드의 결과 JSON 해시는 5회씩 모두 일치했다. 표는 두 입력의 반환 동등성을
검증하며 정확도 점수는 별도의 독립 정답 자료로 계산한다.

## 시간과 크기

단위는 밀리초다. 각 셀은 5개 프로세스의 회당 평균에 대한 중앙값 [최소, 최대]이다.

| 입력과 단계 | 기준선 | 후보 | 중앙값 변화 |
| --- | ---: | ---: | ---: |
| Smart 컴파일 | 0.185 [0.183, 0.185] | 0.187 [0.184, 0.188] | +1.04% |
| Smart 전체 검색 | 4.503 [4.429, 5.810] | 4.579 [4.387, 5.616] | +1.69% |
| Fuzzy + Precise 컴파일 | 0.483 [0.417, 0.494] | 0.439 [0.399, 0.511] | −8.93% |
| Fuzzy + Precise 전체 검색 | 7.623 [7.120, 7.951] | 7.373 [7.054, 7.874] | −3.28% |

모든 시간 범위가 겹쳤다. Node WASM은 3,208,545바이트에서 3,225,025바이트로
16,480바이트(0.51%) 증가했다.
