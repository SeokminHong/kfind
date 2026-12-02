# 한글 앵커의 Canonical 정규화 비용

ASCII와 완성형 한글 음절로 구성된 앵커는 NFC다. Canonical 모드에서는 각 문자를
독립적으로 정준 분해해 NFD 앵커를 만들고, 같은 순회에서 핵심 범위의 접두부 길이를
계산한다. 다른 Unicode가 섞인 앵커는 정준 결합과 순서 처리를 수행한다.

## Canonical 1,000개 신규 질의

기준은 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보는
`96195b0faa3de40f7b32afa028207dc5e813a420`다. Apple M1 Max, RAM 32 GiB,
macOS 26.6.2 (25G83), Rust·Cargo 1.97.0, Python 3.14.8에서 독립 release 실행본을
한 번 예열하고 양쪽을 교대로 각각 5회 실행했다. 명시 품사로 검색 계획을 새로 만들고
대응 원문의 모든 범위를 반환했다. Full POS에서 전체 사전, Smart에서 성분 자원을
사용했다. 표는 프로세스별 합계의 중앙값이다.

| 프로필 | Inflection 컴파일 기준 / 후보 ms | Derivation 컴파일 기준 / 후보 ms | Derivation 전체 기준 / 후보 ms |
| --- | --- | --- | --- |
| Embedded Any | 26.244 / 23.451 | 243.009 / 201.101 | 269.265 / 227.475 |
| Embedded Smart | 27.065 / 26.704 | 244.280 / 225.634 | 277.388 / 258.051 |
| Full POS Any | 26.741 / 24.136 | 242.245 / 201.429 | 268.630 / 227.638 |
| Full POS Smart | 32.626 / 29.981 | 255.599 / 217.609 | 294.640 / 258.026 |
| Full POS Token | 26.674 / 24.092 | 242.244 / 203.095 | 268.347 / 229.298 |

Derivation 컴파일 중앙값은 7.6~17.2% 줄었다. Literal에서 Embedded Smart의 교대 쌍
전체 시간 변화 중앙값은 +1.37%였고, 다른 네 프로필은 –2.51~–0.19%였다.
[Derivation 원시 관측](assets/performance-20-normalization-anchors-derivation.jsonl.gz),
[Inflection 원시 관측](assets/performance-20-normalization-anchors-inflection.jsonl.gz),
[Literal 원시 관측](assets/performance-20-normalization-anchors-literal.jsonl.gz)

고정 UD 71,941행, Canonical 두 구성 각 1,000건, query matrix 2,604건과 hard-negative
45건을 Inflection·Derivation, Any·Smart·Token, NFC·NFD로 실행했다. 919,080개 실행의
전체·핵심 범위, 선택 경로, 형태 규칙, 출처와 진단이 일치했다. 양쪽 사례별 출력
체크섬 묶음은 `f4c4d81b7fe8b36dfa7020d207145df4006388651de38727193fe1f08d49fd7f`다.

## 재현

두 checkout에서 `cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload`을 실행한다.
[종합 실행기](../../tools/morph-compare/workflows/README.md#실행)로 고정 Canonical을
생성하고 다음 명령에서 확장과 경계 정책을 지정한다. Full POS에서만
`KFIND_FULL_POS_LEXICON`, Smart에서만 `KFIND_COMPONENT_RESOURCE`를 제공한다.

```sh
PYTHONPATH=tools/morph-compare/workflows python3 -c '
import json, sys
from pathlib import Path
from datasets import fixture
documents, queries = fixture(Path(sys.argv[1]))
print(json.dumps({"documents": documents, "queries": queries,
                  "schedule": list(range(len(queries)))}), end="")
' "$canonical" > "$workload"
scripts/benchmark-run.sh run --name normalization-anchors -- \
  /usr/bin/time -l "$runner" "$expansion" "$boundary" explicit off off \
  < "$workload" > "$result" 2> "$time_log"
```

- Canonical SHA-256 `ad9efd9a90b317556f63aff7f8207f2ee8117bf650dda4702ec120cd97d7dd70`
- 실행 입력 SHA-256 `9a82908b7e573bb10cad7d16db49be778bbb1fc1466e33dbc0f3b06b409ef5ec`
- Full POS SHA-256 `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`
- Component SHA-256 `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`
- Derivation 관측 SHA-256 `d05ef6a227556ce62bf299d49d92a6dea34fa946dfd952595ba300dcc4da4eb6`
- Inflection 관측 SHA-256 `a5b3bb2a266e805ba600e993b8fed526d4ef1c7f7c39360777a1d2fb5126c343`
- Literal 관측 SHA-256 `4a6894597427d5228bbff06647eb1cd4840dd6c244062ac96278744184473d10`
