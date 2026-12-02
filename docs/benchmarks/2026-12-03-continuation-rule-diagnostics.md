# 연속 규칙 진단의 질의 컴파일 비용

질의 분석기의 규칙 사전은 읽기 전용이다. 검색 계획을 컴파일할 때마다 해당
사전에서 용언 연속 규칙 91개와 체언 연속 규칙 21개의 누락 여부를 다시 찾았다.
7월 기준선의 용언 연속 규칙은 27개였다. 사전에서 빠진 연속 규칙을 분석기 생성 시
한 번 구하고, 질의 계획에서 그 종류의 연속을 소비할 때 기존 진단에 포함한다.

## Canonical 1,000개 신규 질의

기준은 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보는
`d71efbece77586125e6a00633101879f5f5d5347`다. Apple M1 Max, 32 GiB,
macOS 26.6.2 (25G83), Rust·Cargo 1.97.0 및 Python 3.14.8에서 각 빌드의
독립 프로세스를 한 번 예열하고 순서를 번갈아 5회 측정했다. 각 사례는 질의 하나를
컴파일하고 대응 원문에서 전체 범위를 반환한다. 준비된 matcher는 재사용하지 않는다.
Any와 Token은 component 없이 실행했고 Smart는 component를 읽었다.

표는 프로세스별 값의 중앙값 [최솟값, 최댓값]이다. p95는 각 프로세스의 최근접 순위다.
전체는 질의 컴파일, 검색과 결과 투영을 포함한 1,000개 사례 시간의 합이다.

| 프로필 | 기준 / 후보 컴파일 합계 ms | 기준 / 후보 컴파일 p95 µs | 기준 / 후보 전체 ms |
| --- | --- | --- | --- |
| Embedded Any | 25.097 [25.094, 26.229] / 24.632 [24.431, 25.361] | 67.834 / 67.750 | 29.802 / 29.398 |
| Embedded Smart | 26.550 [26.467, 27.689] / 25.530 [25.372, 26.512] | 69.708 / 67.667 | 35.703 / 34.656 |
| Full POS Any | 27.538 [26.045, 28.347] / 25.284 [25.100, 26.400] | 71.000 / 67.083 | 32.439 / 29.981 |
| Full POS Smart | 32.411 [32.077, 33.947] / 31.619 [31.132, 33.706] | 82.667 / 81.333 | 46.006 / 45.374 |
| Full POS Token | 28.145 [26.050, 30.329] / 25.127 [25.115, 27.268] | 73.583 / 67.750 | 32.832 / 29.782 |

측정한 다섯 프로필의 컴파일 시간 중앙값은 1.9–10.7% 줄었다. Full POS Any와 Token의
프로세스별 교대 쌍에서 컴파일 합계가 각각 다섯 번 모두 감소했다. 초기화 중앙값의 차이는
프로필별 −0.035~+0.119 ms, 최고 RSS 중앙값의 차이는 −0.063~+0.078 MiB였다.
다섯 프로필에서 원문 전체 반환 범위와 구조 검증 미완료 표시가 사례별로 일치했다.
[원시 관측](assets/performance-20-continuation-rule-diagnostics.jsonl.gz)

고정 UD 71,941행, Canonical 명시·자동 품사 각 1,000건, query matrix 2,604건과
hard-negative 45건을 Any·Token·Smart, NFC·NFD에서 다시 실행했다. 459,540개 실행에서
전체·핵심 범위, 선택 경로, 출처, 규칙 근거와 질의 진단이 일치했다.
사례별 출력 체크섬 묶음은 양쪽 모두
`51690613f42afc61f09c22600ab18dc67b81d581d0391f814f3ed0f756cf211b`다.

## 재현

두 checkout에서 `cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload`을 실행한다.
[종합 실행기의 고정 입력 생성](../../tools/morph-compare/workflows/README.md#실행)으로
Canonical을 만들고 아래 명령에서 각 빌드의 `runner`와 각 프로필의 `boundary`를 지정한다.
Full POS 프로필에서만 `KFIND_FULL_POS_LEXICON`, Smart에서만 `KFIND_COMPONENT_RESOURCE`를
지정한다.

```sh
PYTHONPATH=tools/morph-compare/workflows python3 -c '
import json, sys
from pathlib import Path
from datasets import fixture
documents, queries = fixture(Path(sys.argv[1]))
print(json.dumps({"documents": documents, "queries": queries,
                  "schedule": list(range(len(queries)))}), end="")
' "$canonical" > "$workload"
scripts/benchmark-run.sh run --name continuation-rules -- \
  /usr/bin/time -l "$runner" inflection "$boundary" explicit off off \
  < "$workload" > "$result" 2> "$time_log"
```

- Canonical SHA-256 `ad9efd9a90b317556f63aff7f8207f2ee8117bf650dda4702ec120cd97d7dd70`
- 실행 입력 SHA-256 `9a82908b7e573bb10cad7d16db49be778bbb1fc1466e33dbc0f3b06b409ef5ec`
- Full POS SHA-256 `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`
- Component SHA-256 `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`
- 원시 관측 SHA-256 `73655d7c9644a623864f6541dbc7ed3be8d039036d924be3d355f2423cd52338`
