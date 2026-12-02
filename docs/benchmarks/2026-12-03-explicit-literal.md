# 명시적 리터럴 질의 컴파일

`lit:` 또는 전역 Literal 품사를 명시한 원자는 표제어의 사전 등재 여부와 관계없이 같은
강제 분석과 문자열을 사용한다. 질의 분석기는 따옴표 리터럴이 사용하는 정확 일치
분석을 그대로 생성한다. 형태 확장·경계·정규화 선택과 `Forced` 출처는 그대로 적용한다.

## Canonical 1,000개 신규 질의

기준은 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보는
`ae81a0bcbab728252fb0c607699fce20daca93b3`다. 고정 Canonical의 질의 문자열과 원문에
전역 `Literal` 품사와 `Inflection` 확장 옵션을 지정했다. 각 사례에서 질의를 컴파일하고
대응 원문의 전체 반환 범위를 생성했다. Embedded는 리소스 없이, Full POS는 전체 사전과
Smart에 한해 성분 리소스를 로드했다. 이 비교의 기본 단위는 준비된 엔진의 신규 질의다.

Apple M1 Max, RAM 32 GiB, macOS 26.6.2 (25G83), Rust·Cargo 1.97.0 및 Python
3.14.8에서 독립 프로세스 1회 예열 뒤 양쪽 순서를 교대하며 각각 5회 측정했다.
표는 프로세스별 1,000개 사례 합계의 중앙값이다.

| 프로필 | 기준 / 후보 컴파일 ms | 기준 / 후보 전체 ms |
| --- | --- | --- |
| Embedded Any | 1.691 / 1.590 | 2.263 / 2.170 |
| Embedded Smart | 1.752 / 1.667 | 2.328 / 2.244 |
| Full POS Any | 2.507 / 1.616 | 3.091 / 2.194 |
| Full POS Smart | 2.851 / 1.629 | 3.422 / 2.207 |
| Full POS Token | 2.483 / 1.591 | 3.032 / 2.145 |

Full POS의 컴파일 시간 중앙값은 정책별로 35.5~42.9% 줄었다. 다섯 프로필의 원문 전체
반환 범위와 구조 검증 미완료 상태가 사례별로 일치했다. 원시 파일에 프로세스 초기화,
최고 RSS, 신규 질의별 시간과 전체 범위를 보존했다.
[원시 관측](assets/performance-20-explicit-literal.jsonl.gz)

고정 UD 71,941행, Canonical 두 구성 각 1,000건, query matrix 2,604건과 hard-negative
45건을 명시적 Literal로 실행했다. NFC·NFD 원문과 Any·Smart·Token의 459,540개 실행에서
전체·핵심 범위, 선택 경로, 출처, 규칙 근거와 진단이 같았다. 사례별 출력 체크섬 묶음은
양쪽 모두 `76428e3d36fa08de781d6276e73eb538b112e3eafdea7f83580c758eb5bcc5f8`다.

## 재현

두 checkout에서 `cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload`을 실행한다.
[종합 실행기](../../tools/morph-compare/workflows/README.md#실행)로 생성한 Canonical의
각 작업에 `pos=literal`을 설정한다. 프로필별 `boundary`와 리소스를 지정하고
각 실행본에서 다음 명령을 교대로 실행한다.

```sh
PYTHONPATH=tools/morph-compare/workflows python3 -c '
import json, sys
from pathlib import Path
from datasets import fixture
documents, queries = fixture(Path(sys.argv[1]))
for query in queries:
    query["pos"] = "literal"
print(json.dumps({"documents": documents, "queries": queries,
                  "schedule": list(range(len(queries)))}), end="")
' "$canonical" > "$workload"
scripts/benchmark-run.sh run --name explicit-literal -- \
  /usr/bin/time -l "$runner" inflection "$boundary" explicit off off \
  < "$workload" > "$result" 2> "$time_log"
```

- Canonical SHA-256 `ad9efd9a90b317556f63aff7f8207f2ee8117bf650dda4702ec120cd97d7dd70`
- 실행 입력 SHA-256 `296b8d25e4567c2d0171a20d5f8f54e363397c8a2ce14f6ba4b5acdf7bcbac5a`
- Full POS SHA-256 `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`
- Component SHA-256 `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`
- 원시 관측 SHA-256 `fafe3f9156f6aba1539060cf119e8334c63662a7b6dc758c8bd5d02fcae56533`
