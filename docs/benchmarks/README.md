# 벤치마크

이 문서는 benchmark의 현재 실행 방법과 측정 계약을 설명한다. 개별 보고서는 해당 측정의
입력, 환경과 결과를 보존하며, 현재 제품 계약은 [`specs/kfind.md`](../../specs/kfind.md)
색인과 연결된 분야별 사양을 따른다.

## 종합 검색 워크로드

[종합 실행기](../../tools/morph-compare/workflows/README.md)는 원문 검색,
표제어·품사 검색, 색인 후보와 원문 검증을 같은 UTF-8 범위 형식으로 수집한다.
고정 품질 fixture와 실제 문서 규모·갱신·반복 질의를 각각 실행할 수 있다.
빌드별 배포 크기, 브라우저 main thread와 Worker 및 스택 표본은 독립 실행으로 기록한다.

[구조화 텍스트 실행기](../../tools/morph-compare/real_corpus/structured-search.mjs)는
형식 변환 사례와 출처를 고정한 자연 원문에서 회수율과 원문 조각을 확인한다.
실행 시간과 RSS는 같은 입력의 원문 경로와 선택한 형식 경로에서 측정한다.

## 누적 성능 기준선

주요 최적화와 릴리스는 직전 main에 더해 동일한 과거·릴리스 기준선과
비교한다. 기준별 Git revision과 tree, 실행기, 자원·입력 체크섬, 원시 관측,
전체 반환의 체크섬을 보존한다. 실제 배포 구성과 공통 입력·자원 대조에는
서로 다른 원시 관측을 사용한다.

빠른 대조는 변경한 모드의 Canonical 또는 해당 반복·미적중 입력에서 실행한다.
Core 경로의 주요 변경은 Embedded와 Full POS, 신규·준비된 질의 및 영향을 받는
Native·WASM 경로를 포함한다. 릴리스 평가는 선택 기능, 100 MiB·1 GiB의 자연 원문,
배포 초기화와 결과 반환까지 확인한다. 관측한 시간 차이는 같은 실행의 표본 변동과
후보 수·할당·크기 및 전체 반환의 근거와 함께 판단한다.

## 전역 실행 lock

공식 benchmark script는 build와 resource 준비 전에 Git common directory의 global lock을
획득한다. 같은 저장소의 다른 worktree에서 이미 benchmark가 실행 중이면 종료될 때까지
대기하며, 이 대기 시간은 workload 측정에 포함하지 않는다.

```console
scripts/benchmark-run.sh status
scripts/benchmark-run.sh status --json
scripts/benchmark-run.sh doctor
```

`status`는 현재 owner의 benchmark 이름, worktree, revision, command, PID, 경과 시간과
supervisor·자식 process의 생존 상태를 표시한다. 자식 PID는 supervisor가 종료 신호를
자식 process group에 전달할 준비를 마친 뒤 표시한다. 상태 확인 실패만으로 운영체제가 보유한 lock을
강제로 해제하지 않는다. 기본 대기와 실행 timeout은 모두 제한 없음이다. 초 단위 제한은 다음
환경 변수로 설정한다.

```console
KFIND_BENCHMARK_WAIT_TIMEOUT=3600 scripts/benchmark-morphology.sh
KFIND_BENCHMARK_RUN_TIMEOUT=7200 scripts/benchmark-morphology.sh
```

대기 기한이 지나면 명령을 시작하지 않고 exit code 75를 반환한다. 실행 timeout은
exit code 124를 반환한다. raw `cargo`, `docker`나 임의의 재현 명령도 직렬화하려면
공통 runner로 감싼다.

```console
scripts/benchmark-run.sh run --name custom-check -- command arg
```

`scripts/benchmark-1gib.sh`는 고정 seed로 1 GiB mixed corpus를 생성하고 `kfind --literal --quiet --no-ignore`와 `rg -F --quiet --no-ignore`의 warm-cache 전체 scan을 비교한다.

```console
scripts/benchmark-1gib.sh
```

corpus는 기본적으로 `target/benchmark/1gib-mixed`에 생성되고 보고서 작성 뒤 삭제된다. 반복 측정을 위해 보존하려면 다음 환경 변수를 사용한다.

```console
KFIND_BENCH_KEEP_CORPUS=1 scripts/benchmark-1gib.sh
KFIND_BENCH_KEEP_CORPUS=1 KFIND_BENCH_REUSE_CORPUS=1 scripts/benchmark-1gib.sh
```

`KFIND_BENCH_RUNS`, `KFIND_BENCH_SCAN_REPETITIONS`, `KFIND_BENCH_REPORT`와 `KFIND_BENCH_*` corpus 설정을 환경 변수로 덮어쓸 수 있다. 공식 인수 보고서는 기본값을 사용한다.

이미 빌드한 release binary를 측정할 때는 `KFIND_BENCH_SKIP_BUILD=1`, `KFIND_BENCH_KFIND_BIN`, `KFIND_BENCH_GENERATOR_BIN`, `KFIND_BENCH_REVISION`을 함께 지정한다. 보고서의 revision과 실제 binary가 일치하도록 호출자가 보장해야 한다.

## 형태 질의와 정규식 검색 기준선

동일한 7개 명시적 품사 질의를 full-POS any/smart 형태 검색, 활용형 열거 정규식과 짧은 어간
정규식으로 실행한다.

```console
scripts/benchmark-search-baseline.sh
```

고정 fixture는 질의마다 positive 8개와 negative 8개를 두며 held-out 품질 fixture가 아닌
검색 전략 진단용 constructed fixture다. 품질은 raw와 contract-adjusted TP·TN·FP·FN,
precision·recall·F1을 모두 기록한다. 같은 정규식을 실행한 `rg`와 `grep`의 matching line
집합이 다르면 측정을 실패시키며, 품질은 정규식 전략별로 합치고 실행시간은 도구별로 분리한다.
Kfind는 any와 smart를 품질·실행시간에서 각각 독립된 행으로 보존한다.

성능은 112개 문장을 반복한 단일 파일에서 7개 질의를 각각 fresh process로 실행한다.
방법 순서를 순환하며 warm-up 2회 뒤 10회 측정하고 batch wall time의 median·min·max·p95와
effective MiB/s를 기록한다. 기본 보고서는
`target/benchmark/search-baseline/<revision>/report.json`과 `report.md`다.
`KFIND_SEARCH_BASELINE_RUNS`, `KFIND_SEARCH_BASELINE_WARMUP`,
`KFIND_SEARCH_BASELINE_REPETITIONS`로 smoke 설정을 지정할 수 있지만 승인 보고서는 기본값을
사용한다.

사이트 snapshot은 승인한 JSON 보고서에서 다음 명령으로 생성한다.

```console
python3 tools/search-baseline/export_site_snapshot.py \
  target/benchmark/search-baseline/REVISION/report.json \
  docs/benchmarks/site-search-baseline.json
```

## 경로 정렬 출력

`--sort path`의 결과 메모리, 정렬 조정 비용과 입력 편중을 분리해 측정한다.

```console
scripts/benchmark-sorted-output.sh
```

고정 생성기는 동일한 match 행을 반복한 high-hit, 모든 행의 내용이 다른 high-hit,
많은 작은 파일에 match가 없는 low-hit corpus를 만든다. 반복과 고유 high-hit을 함께
보아 반복 샘플에만 유리한 캐시·분기 효과를 분리하고, low-hit으로 경로 수집
비용을 감시한다. 각 corpus에서 sorted와 unsorted를 fresh process로 교대 실행하며,
warm-up 1회 후 wall time과 peak RSS를 5회 기록한다. 결과 TSV와 input·binary checksum,
revision, 도구 버전은 `target/benchmark/sorted-output/<revision>`에 저장한다.

이미 build한 binary는 `KFIND_BENCH_SKIP_BUILD=1`, `KFIND_BENCH_KFIND_BIN`,
`KFIND_BENCH_REVISION`으로 지정한다. 기준과 후보는 같은 `KFIND_BENCH_THREADS`, fixture 크기와
실행 횟수를 사용해야 한다.

## 검색 질의 컴파일

단일 atom, 8 atom phrase와 8 atom disjunction compile benchmark는 다음 명령으로 실행한다.

```console
scripts/benchmark-criterion.sh query_compile
```

빠른 smoke 측정에는 마지막에 `--quick`을 추가한다. 목표 판정에는 기본 sample 설정과
`target/criterion/query_compile/*/new/sample.json`의 1회당 시간 p95를 사용한다.

## 에이전트 hook

Agent hook의 fresh-process 비용은 같은 release 설정으로 빌드한 기준·후보 binary의
`--version` 시작 비용을 교대 측정하고, 후보의 Codex 허용·차단과 Gemini 차단 workload를
분리해 측정한다. `SessionStart` 지침을 제공하는 변경은 session workload를 함께 측정한다.

```console
python3 tools/agent-hook-benchmark/benchmark.py \
  --baseline /path/to/baseline/kfind \
  --baseline-revision BASELINE_REVISION \
  --candidate /path/to/candidate/kfind \
  --candidate-revision CANDIDATE_REVISION \
  --output target/benchmark/agent-hook/report.json
```

각 workload는 기본적으로 10회 warm-up 뒤 200회 fresh process로 실행한다. runner는
실행 전 결정과 session context를 포함한 hook protocol 응답을 매회 검증하고 latency
median/min/max/p95, binary·입력 checksum,
실행 환경을 JSON에 기록한다. 기준에는 hook 경로가 없으므로 기준·후보 비교는 공통
`--version` workload에만 적용하며, hook 허용·차단 비용은 후보 절대값으로 보고한다.

## 구 matcher

일반적인 다중 match corpus와 반복 span·큰 gap의 병적 입력을 각각 측정한다.

```console
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_find_all
cargo bench -p kfind-testkit --bench query_matcher -- matcher/grouped_find_all
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_find_all_repeated
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_input_searcher_repeated_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_input_searcher_repeated_line_exists
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_input_searcher_missing_atom_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/phrase_input_searcher_sparse_tail_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/context_repeated_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/context_alternating_spacing_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/context_constant_neighbors_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/context_unique_neighbors_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/context_unique_current_long_line
cargo bench -p kfind-testkit --bench query_matcher -- matcher/build_and_find_structural_exact
```

## Disjunction matcher

두 literal alternative가 전체 고정 corpus를 하나의 anchor engine으로 검색하는 경로를 측정한다.

```console
scripts/benchmark-criterion.sh matcher/disjunction_find_all
```

## 괄호 질의 CLI

네이티브 CLI의 기존 구 검색과 괄호 대안 검색을 같은 입력에서 fresh process로 측정한다.
기준·후보 release binary를 각각 빌드한 뒤 다음 runner에 절대 경로와 Git revision을 전달한다.
기본값은 각 workload의 warm-up 2회와 측정 20회이며, 기존 구는 기준·후보 실행 순서를
교대한다. runner는 JSON 결과 수와 기존 구의 양쪽 출력을 확인하고 입력·binary checksum,
median/min/max/p95를 JSON 보고서에 기록한다.

```console
python3 tools/query-cli-benchmark/benchmark.py \
  --baseline /path/to/baseline/kfind \
  --candidate /path/to/candidate/kfind \
  --baseline-revision BASELINE_SHA --candidate-revision CANDIDATE_SHA \
  --output target/benchmark/query-cli/report.json
```

앞의 phrase benchmark는 입력의 anchor·atom span 수집과 leftmost-longest non-overlapping 결과 선택을
포함한다. `grouped_find_all`은 괄호로 묶은 대안 뒤에 이어지는 atom을 한 번의 scan에서 찾는다.
`phrase_find_all_repeated`는 가능한 atom 조합을 모두 만들어 메모리에 쌓지 않는지 감시한다.
`phrase_input_searcher_repeated_line`은 줄바꿈 없는 한 줄의 여러 결과를 실제 metadata 출력 경로로
수집할 때 남은 입력을 반복해서 다시 스캔하지 않는지 감시한다.
`phrase_input_searcher_repeated_line_exists`는 같은 입력의 metadata 없는 존재 판정 경로를 분리해
측정한다.
`phrase_input_searcher_missing_atom_long_line`은 둘째 atom의 raw anchor가 없는 1 MiB 단일 줄에서
verifier와 atom span 적재를 건너뛰는지 감시한다. 모든 atom이 있는 병적 줄의 메모리 상한과는
분리해 해석한다.
`phrase_input_searcher_sparse_tail_long_line`은 둘째 atom을 줄 끝에 한 번 넣어 prefilter를
통과시키고, max-gap 밖의 첫 atom candidate를 active state에서 제거하는지 감시한다.
`context_repeated_long_line`은 문맥 candidate마다 전체 줄의 UTF-8을 반복 검증하지 않는지 감시한다.
`context_alternating_spacing_long_line`은 두 문맥 형태가 교대할 때의 비용을 감시한다. 반복·교대
workload는 모두 warm cache hit에 편중될 수 있다. Byte 수와 match 수가 같은
`context_constant_neighbors_long_line`과 `context_unique_neighbors_long_line`을 함께 측정해
반복 context hit와 고유 context miss를 분리한다.
`context_unique_current_long_line`은 현재 token까지 매번 바꾼 거부 입력으로 query 불변 token
graph 재사용이 불가능한 miss 비용을 감시한다. `build_and_find_structural_exact`는 matcher 생성과
첫 구조 검색을 함께 측정해 lazy graph 준비가 steady-state 수치에 가려지지 않게 한다.

## TUI pager 연속 입력 scroll

고정 2,000행 fixture에서 `j`를 50 Hz로 반복 입력하며 PTY를 계속 소비해, viewport 크기별
scroll frame 수와 출력 bytes, 최종 offset 도달 시간을 측정한다.

```console
python3 tools/tui-scroll-benchmark/benchmark.py \
  --binary target/release/kfind \
  --revision "$(git rev-parse HEAD)" \
  --label candidate
```

측정 결과는 실행 환경과 입력 checksum을 포함한 개별 보고서에 기록한다.

## TUI pager index 메모리

내장 pager가 임시 파일과 별도로 유지하는 원문 줄 인덱스와 레이아웃 인덱스의 메모리·시간을
일반 결과와 일치별 전개 결과에서 측정한다. `display_rows`는 화면 행의 개수이며, 인덱스 항목
수는 각 구조가 메모리에 보유한 항목의 개수다.

```console
cargo run --release --locked -p kfind-cli \
  --features pager-memory-benchmark \
  --bin kfind-pager-memory-benchmark -- \
  SOURCE_LINES MATCHES_PER_LINE TERMINAL_WIDTH
```

## Full POS 초기화

native CLI와 Node WASM이 full POS resource를 초기화하는 시간과 RSS를 literal scan과 분리해
측정한다.

## 선택적 component 초기화

resource 없는 Rust/WASM engine과 생성 후 compact component resource를 수동 초기화한 engine의
시간과 RSS를 분리해 측정한다. native 결과는 morphology report의 `component_startup`, WASM
결과는 별도 JSON에 기록한다.

```console
scripts/benchmark-morphology.sh
pnpm --dir packages/kfind run benchmark:startup
```

## 구조 제약

제품용 `ConstraintResolver`의 구조 판정을 고정 문장 배치에서 측정한다. full morphology
cost-lattice 진단은 이 제품 benchmark에 포함하지 않는다.
진단의 `path_presence`는 등록된 그래프에서 질의를 포함하는 경로와 제외하는
경로 중 어느 쪽이 관측됐는지 기록한다. 양쪽 경로가 있으면 비용이 서로 달라도
`both`를 기록한다. 분석 창·노드 한도, 리소스 오류 등으로 평가를 마치지 못한
경우에는 경로 관측값을 비워 둔다.

```console
scripts/benchmark-criterion.sh structural_constraint
```

`structural_constraint/resolve_candidate`는 고정된 짧은 제품 문맥을 측정한다.
`structural_constraint/prepare_dense_token_graph`는 node 상한에 가까운 합성 token graph를 매번
새로 준비해 시작 위치별 edge 탐색의 최악 복잡도를 감시한다. Nominal prefix, ending suffix와
predicate-connective 경계처럼 여러 구조 기능이 소비하는 도달성 사실은 token 준비당 한 번만
계산한다.
`structural_constraint/prepare_dense_unique_pos_token_graph`는 같은 edge 수의 모든 분석에 고유 POS
문자열을 사용한다. Resource decode는 측정 밖에 두고 반복 POS workload와 함께 비교해 token 준비
개선이 문자열 반복이나 높은 cache·intern hit율에 의존하지 않는지 확인한다. Resource decode 비용과
상주 메모리는 morphology startup 측정으로 분리한다.
`structural_constraint/prepare_dense_component_token_graph`는 같은 4,032개 edge에 정렬된 source
component를 포함한다. POS만 있는 workload와 함께 측정해 graph가 component record마다 중첩
allocation을 다시 만드는 회귀와 component 순회 비용을 분리한다.
`structural_constraint/resolve_dense_preferred_paths`는 준비된 밀집 graph에서 서로 다른 component
후보의 최소 unit 경로 판정을 순환한다.
`structural_constraint/reject_ambiguous_particle_suffix_*`는 완성 경로가 없는 다분기 suffix의
12개·20개 반복 입력을 각각 거부해 중복 재귀와 stack 성장 회귀를 감시한다. 모든 workload를 함께
비교한다.
`structural_constraint/select_dense_nominal_particle_facts`는 준비된 token graph를 공유한 선택 비용,
`structural_constraint/prepare_dense_nominal_particle_context`는 같은 입력의 graph 생성부터 선택까지를
측정한다. 두 workload를 함께 비교해 graph 공유 표본의 편중을 확인한다.

## 형태 품질·성능 비교

수동 검토를 통과한 UD Korean-Kaist test 문장에서 `kfind` embedded/full-POS를 실행하고
Kiwi·Lindera·MeCab-ko·KOMORAN의 고정 품질·성능 스냅샷과 lemma/POS/span task를 비교한다.
full-POS 프로필은 제품 기본 CLI와 같은 enriched 용언 metadata를 함께 읽고, embedded
프로필은 두 외부 어휘 resource를 모두 읽지 않는다.
기본 실행은 kfind만 다시 측정하고 외부 결과는 저장된 스냅샷에서 읽는다. dev의 VCP/VCN
분석 slice는 성능 측정에서 제외한다.
`any`의 선택 구조 회수는 `KFIND_COMPONENT_RESOURCE`에 검증할 리소스를 지정한 실행에서
측정한다. 리소스 사용 여부가 서로 다른 Any 결과는 별도로 기록한다.
Canonical fixture에는 샘플링 후보 전체를 수동 검토해 표준 맞춤법을 확인한 Korean-Kaist
문장만 넣는다. 검토에서 제외한 Korean-Kaist 문장은 query-level gold가 없는 sentence
registry로 보존하며 canonical 품질 합계에 넣지 않는다.
Korean-KSL은 source-signal과 quota 보충 후보 전체를 수동 검토하고, 실제 오류로 확정한 문장만
별도 scored Robust 500-case로 만든다. 명시적 품사는 kfind와 외부 분석기 4종의
precision·recall·F1, 오류 class·scope별 품질과 성능을 비교한다. 무품사 kfind Human 결과는
입력 계약이 다르므로 별도 workflow로 보고한다. 현재 기준선은 `robustness=off`이며 fresh
process warm-up 1회 뒤 5회 측정한 초기화, cases/s, p50/p95, RSS의 median/min/max를 기록한다.
Robust 점수와 canonical 점수는 합치지 않는다.
별도 human fixture는 품사 옵션과 atom 태그를 생략하고, query 표제어가 어떤 지원 품사로도
없는 문장을 negative로 사용한다. embedded/full-POS의 smart/any 품질·성능과 auto plan
사용성을 같은 보고서의 `human_untagged` 절에 기록한다. 무품사 결과를 개선하기 위해 fixture,
gold 또는 negative 선택을 바꾸지 않는다.
고정 1,000-case fixture와 별도로 `query_matrix` 절은 canonical positive가 있는 고유 문장마다
정렬된 존재 질의를 최대 3개로 늘리고, 각 positive와 같은 품사의 부재 질의를 같은 문장에
대응시킨다. 명시적 품사 matrix는 kfind와 외부 분석기 4종, 별도 무품사 matrix는 kfind의
사람용 profile을 측정한다. 질의별 품질·성능과 문장별 모든 질의 회수율을 함께 기록하며,
strict와 contract-adjusted 기대값을 각각 적용한 confusion matrix와 문장 회수율을 병렬로
보존한다. 두 recall의 95% 구간은 문장 group 단위 cluster bootstrap으로 계산한다. 이 결과는
canonical 회귀선과 합치거나 대체하지 않는다.
명시적 품사 `smart` 변경은 고정 development에서 FNᶜ를 우선 줄이고 contract-adjusted precision
99.00% 하한과 hard-negative 신규 FPᶜ 0을 지킨다. FNᶜ가 같은 후보끼리만 FPᶜ를 비교한다.
문법 근거가 부족한 후보 배제를 제거하는 변경은 raw FP 또는 FPᶜ가 늘어날 수 있다.
[기술 사양의 평가 기준](../../specs/verification.md)에 따라 증가 범위와 근거를 기록한다.
Development의 비표준 붙여쓰기는 수동 registry에 계약 평가 제외로 기록한다. gold 정렬 오류는
계약 음성으로 기록한다. 두 경우 모두 raw 결과를 보존하고 판단 근거와 두 지표의 차이를 보고한다.
보고서는 corpus-gold TP·FP·TN·FN과 precision·recall·F1을 raw 지표로 보존한다.
`contract_expected`가 있는 fixture에는 TPᶜ·FPᶜ·TNᶜ·FNᶜ와 contract-adjusted
precision·recall·F1을 추가한다. Contract registry는 문법 구조로 구분할 수 없는 동형이의와
source component를 contract positive로, gold 정렬 오류를 contract negative로 교정한다.
모든 계약 검토에 대조 예문을 남긴다. 동형이의는 같은 표면형의 양쪽 해석이 각각 성립하는
문장을 등록한다. 계약 양성으로 확정하기 전에 원문과 대조문 각각에서 표적 범위를 짚고,
어절·성분 경계, 활용, 조사 결합과 수식 관계를 검토한다. 용언 분석은 표적과 인접 어미가
함께 성립하는지 확인한다. 두 분석이 원문의 같은 자리에서 모두 성립하는 근거를 기록한다.
원문에서 문법적으로 가를 수 있는 오류와 근거가 부족한 사례는 기존 계약으로 집계한다.
같은 원문·질의·품사의 다른 원문 양성 행을 추가 반환의 근거로 쓸 때, 해당 행의
검토 범위가 등록되어 있으면 그 범위를 사용한다. 원문 GSD와 등록 교정 GSD 간에도
동일한 문장·질의·품사의 검토 양성 범위를 추가 반환에 재사용한다. 재사용할 정답 근거가 없는 추가
반환은 미판정으로 남기고 0건 달성 판정에 반영한다.
원래 양성을 계약 음성으로 교정한 행은 반환 범위가 하나라도 있으면 계약 오탐이다.

구조 판정과 gold 교정은 다른 분석이 성립하는 문장을, 비표준 표기 제외는
대응하는 표준 표기를 남긴다. Gold 교정의 대조문에서는 질의 표면이나 대응 활용이
다른 품사나 어절·성분 경계로 분석되는 위치를 짚는다. 두 문장의 표면형과 판정 근거를
함께 기록한다.
서로 다른 질의 분석을 비교할 때는 원문과 대조문 각각에 두 질의를 실행하고,
표적의 전체 반환 범위와 겹치는 반환이 있는지 확인한다. 문법상 기대값과 실제
반환 결과를 함께 남긴다.
이전 검토에서 발견한 결함을 수정할 때는 원래 질의의 실제 반환을 다시 확인한다.
정답·계약 보정의 수정과 제품 반환의 수정에 각각 검증 결과를 남긴다.

#### 오탐 증가 검토

1. 동일한 평가 입력·설정·리소스와 기존 계약으로 기준선과 후보를 채점한다. 리소스가
   변경 대상이면 나머지 조건을 고정하고 양쪽 리소스 버전을 기록한다. 총 FP 증감과
   별개로 새로 FP가 된 행과 기존 적중 행에 추가된 잘못된 범위를 확인한다. 질의·품사·
   원문과 변경 전후의 전체 UTF-8 반환 범위를 비교한다.
2. 새 반환을 허용한 규칙이나 리소스 변경까지 추적한다. 사전 분석이나 문법 구조로
   경쟁 분석을 배제할 수 있으면 그 근거를 적용해 오탐 증가 없이 누락을 줄이는
   후보를 검증한다. 같은 구조에서 어휘를 바꾼 예문, 경쟁 분석이 실제로 성립하는
   대조군, 복구한 양성 범위를 재검사하고 고정 평가에서 FP와 FN을 함께 비교한다.
3. 원문에 실제 질의 성분이 있다는 독립 근거가 있으면 gold 정렬의 계약 보정을 검토한다.
   경쟁 분석의 동형이의 여부는 위 원문 검토 기준을 적용해 판정한다.
4. 새 계약 검토를 기준선과 후보에 동일하게 적용해 다시 채점한다. 보고서에 raw와
   contract-adjusted FP·FN, 새 오탐의 원인, 제품 판정 수정과 계약 검토의 근거,
   남은 미판정 건수를 기록한다. FP 증가가 남으면 시도한 후보에서 양성 회수와
   오탐이 어떻게 달라졌는지 기록하고 해당 workflow의 품질 기준으로 판단한다.

원문에서 문장을 가져와 회귀 사례를 등록할 때는 목표 형태소를 포함한 문장 전체의
맞춤법과 띄어쓰기를 검토한다. 의미를 유지한 교정문과 원문, 교정 근거를 보존하고,
같은 문장을 공유하는 평가 질의에 함께 반영한다. 교정문의 표제어와 품사, 관련 정답의
UTF-8 바이트 범위를 확인한다. 같은 실행 파일로 원문과 교정문을 비교해 교정 효과를
확인하고, 같은 교정 입력으로 기준선과 후보를 실행해 제품 변경의 효과를 확인한다.
원문 결과와 입력별 체크섬을 보존하고, 교정 위치와 독립적인 범위 오류도 기록한다.
표준 입력에서의 형태 판정은 교정문에서 확인한다. 원문에서만 재현되는 차이는
비표준 입력의 결과로 기록하고 표준 입력의 경쟁 분석 배제 근거에서 제외한다.
범위 fixture의 `orthographic-correction`은 원래 경계 모드에서 원문과 원래 정답을
그대로 채점하고, 교정문에서는 등록한 범위가 전체 반환 범위인지 검사한다.
GSD 표준문 평가는 맞춤법과 문법이 맞는 문장을 대상으로 한다. 원문에서 의도적으로
사용한 축약·구어 표현은 그대로 사용한다. 교정 후에도 오류가 남은 문장은
raw 결과를 보존하고 계약 평가에서 제외하며, 사유와 제외 문장·질의의 건수 및 분모를 기록한다.
제외 여부는 문장 전체와 실제 표적에 미치는 영향을 확인한 뒤 결정한다. 문장 부호만
보완하거나 출처로 누락 내용을 확인할 수 있으면 교정본을 평가한다.
품사, 조사 또는 인접 성분의 문법 구조로 판별할 수 있으면 해당 구조에 따른 기대값으로
채점한다. 원본 gold가 그 기대값과 일치하면 그대로 유지하며, 오탐과 누락은 raw와
contract-adjusted 양쪽에 집계한다.
비문·비표준 입력은 표준 입력 계약 밖이므로 보정 분모에서 제외할 수 있다.
계약에 속하는 표준 문법은 비용, profile, 구현 상태와 관계없이 보정 분모에 포함한다.
kfind와 외부 제품의 모든 품질 표·차트는 원본 정답과 제품 계약에서의 결과를 각각 확인할
수 있도록 raw와 contract-adjusted를 나란히 표시한다. Contract review가 없는 fixture는
raw confusion matrix를 contract-adjusted 값으로 복사하고 `reviewed_cases=0`을 기록한다.
성능은 작업의 실행 비용을 다루므로 initialization, 처리량, 지연 시간과 RSS를 workload별
단위로 기록한다.

Smart 형태 판정의 [측정 조건과 회귀 정책](../../specs/verification.md#204-회귀-정책)은
교정 GSD의 표적 회수와 고정 음성의 경쟁 후보 판정처럼 비용이 다른 입력에 각각 적용한다.
질의별 p95는 실행마다 최근접 순위로 계산한다. macOS 네이티브 runner는 RSS를
`/usr/bin/time -l`로 수집하며, Linux runner의 `VmHWM`과 수집 범위를 구분해 기록한다.
Site의 Canonical, query matrix와 Robust explicit-POS 절은 각각 kfind
`embedded/full-POS × any/smart` 4개 profile과 외부 분석기 고정 설정을 같은 순서로 표시한다.
각 절은 F1 chart, raw·contract-adjusted confusion matrix와 같은 fixture의 성능 표를 함께
제공한다. Workload가 다른 행을 합치거나 성능 단위를 공통 점수로 환산하지 않는다.
검색 워크플로 차트는 `site/scripts/export-workflow-charts.mjs`에서 보고서 JSON과
압축된 원시 관측을 읽어 생성한다. `site/scripts/render-benchmark-charts.mjs`는 이 값과
품질 스냅숏을 Apache ECharts로 렌더링해 공개 사이트의 SVG를 만든다. 원문 크기별 시간과 반복 비용은 보고서의 중앙값을
사용하고, 지연 분포는 개별 질의 시간의 경험적 누적 분포를 사용한다. 한·영 사이트
빌드가 동일한 차트 데이터를 사용한다.
Canonical·hard-negative의 contract-positive 분모는 `PNᶜ = TPᶜ + FNᶜ`로 표기한다.
Recall 개선 보고서는 `PNᶜ`, `FNᶜ`와 `recallᶜ = TPᶜ / PNᶜ`를 함께 기록한다.
보고서의 `product_workflows`는 에이전트용 `embedded + any + 명시적 품사`와 사람용
`full-POS + smart + 무품사`를 먼저 제시하고, 전체 profile 행렬은 진단 자료로 둔다.
`product_use_cases`는 같은 두 profile을 100 MiB·1,000파일 고정 코퍼스의 독립 CLI
process로 실행하여 wall time, 처리량, peak RSS를 기록한다. 라이브러리 resource 조합의
초기화 시간과 peak RSS는 CLI workload와 분리한다.
`product-workflows.svg`는 profile별 precision·recall·F1·FP 후보와 실제 CLI 비용을 함께
표시하고 두 측정 단위가 다름을 명시한다.
`product-external-comparison.svg`는 같은 explicit-POS fixture와 gold에서 Agent, User와 외부
분석기 4종의 precision·recall·F1, 초기화, 처리량, p95와 peak RSS를 표시한다. Agent와 외부
분석기는 품사를 명시하고 User는 같은 query에서 품사를 제거한다. 따라서 동일 입력의 backend
순위가 아니라 실제 persona 입력을 반영한 제품 비교로 해석한다.
`robustness-quality.svg`는 같은 자연 오류 explicit-POS fixture에서 kfind Agent와 외부 분석기
기본 설정의 precision·recall·F1, target-span과 context-only recall을 비교한다.
`robustness-performance.svg`는 같은 행의 초기화, 처리량, p95와 peak RSS를 표시한다. 두 chart는
250 positive·250 negative, target-span positive 100건, context-only positive 150건,
`robustness=off`와 canonical 표준문 점수에 합산하지 않는다는 조건을 내부 subtitle에 보존한다.

외부 스냅샷은 test fixture, 성능 schema나 고정한 도구·어댑터 설정이 바뀔 때만 갱신한다.
Case ID·문장·query·품사·gold span을 유지한 채 contract review annotation만 적용한 fixture는
적용 전 fixture SHA-256을 외부 스냅샷 정합성에 사용하고, 적용 후 SHA-256을 품질 report
identity로 사용한다.
기본 명령은 fixture·schema 불일치에서 자동 실행하거나 오래된 결과를 쓰지 않고 실패한다.
기본 benchmark 이미지는 `kfind` runner만 빌드하고, 외부 분석기와 전용 runner는 별도 refresh
이미지에서만 빌드한다.
기본 이미지 빌드에서 같은 full POS 사전과 component resource로 `verify-gold`를 실행한다.
PR의 morphology smoke에서도 고정 회귀의 실제 검색 결과를 검사하며, 검사는 benchmark
측정 구간 밖에서 실행한다.

```console
scripts/benchmark-morphology.sh
scripts/refresh-morph-baselines.sh
python3 tools/morph-compare/export_site_snapshot.py \
  target/morph-benchmark/report.json docs/benchmarks/site-morphology.json \
  --revision "$(git rev-parse --short=12 HEAD)"
```

`benchmark-morphology.sh`는 기본적으로 현재 단계와 최종 보고서 경로만 stdout에 출력하고,
실패 진단은 stderr에 출력한다. Docker 빌드 과정과 생성된 Markdown 보고서 전문이 필요하면
`KFIND_MORPH_VERBOSE=1 scripts/benchmark-morphology.sh`를 사용한다.

`site-morphology.json`은 공개 site의 세 morphology workload가 소비하는 profile별 품질·성능과
원본 report의 revision, SHA-256만 보존한다. Site는 이 JSON의 raw와 contract-adjusted 값을
D3로 렌더링하고 같은 profile 순서로 성능 표를 만든다. 승인
보고서와 site snapshot을 갱신할 때 같은 변경에서 다시 생성한다.

관련 현재 계약은 다음 문서에 있다.

- [구조 기반 국소 형태 판정 계약](selective-morphology.md)
- [형태소 검색 품질 검증 계약](morphology-quality.md)
- [명사 smart-boundary 계약](nominal-boundary.md)
- [copula smart-boundary 계약](copula-boundary.md)
- [비표준·오타·띄어쓰기 입력 robustness 후속 설계](noisy-text-robustness-plan.md)
- [비표준·오타·띄어쓰기 입력 평가 계약](noisy-text-robustness-evaluation.md)

## SQLite 문자열 인덱스

직접 matcher 전체 스캔, SQL 스칼라 함수, FTS5 trigram, 인코딩 1–3 gram FTS5,
일반 posting과 혼합 방식을 같은 문서·질의에서 비교한다. SQLite 버전을 고정하기 위해
benchmark runner는 bundled SQLite를 빌드한다.

기존 원문에 대한 규모별 측정은 `cargo build -p kfind-sqlite --example scale
--release --features bundled --locked`로 실행기를 빌드한다. `scale build`는
`tools/retrieval-prototype/corpus.mjs`가 출력한 JSONL로 DB를 구성한다.
`scale read`는 gram과 SQL 전략을 비교하고, `scale parallel`은 여러 연결의
읽기를 측정한다. `KFIND_SCALE_MIXED=1`은 WAL에서 동시에 원문을 갱신한다.
PostgreSQL은 [후보 묶음 실행 도구](../../tools/retrieval-prototype/README.md)를 사용한다.

```console
bash scripts/benchmark-sqlite-retrieval.sh
```

문서 수와 문서당 줄 수를 독립적으로 바꾸며 각 조합에서 fresh-process 워밍업 1회 뒤
5회를 기록한다. 각 process는 질의별 첫 실행과 같은 matcher·계획의 반복 실행 8회를
기록한다. 메모리, 입력 checksum과 원시 결과는 출력 디렉터리에 보존한다.

## 형태 prefix index

고정 MeCab snapshot의 표면형·품사·연결 ID·비용을 보존한 morphology index에서 packed
Double-Array trie와 FST의 크기, 초기화, exact lookup, common-prefix 열거와 RSS를 비교한다.

```console
scripts/benchmark-morph-index.sh
```

## 실제 기술 문서 검색 작업

`tools/morph-compare/real_corpus/task_search.py`는 고정 source manifest의 전체 파일을
검증한 뒤 기존 blind query를 실행한다. 한 source의 명시적 파일 집합을 같은 입력으로
검색하며 Agent embedded/any, User full-POS/smart와 표제어 그대로의 고정 문자열 검색을
비교한다. 정규식 수작업 확장이나 LLM 호출은 포함하지 않는다.

양성 사례의 정답 파일·주석 위치 발견률, 후보 파일·줄·UTF-8 byte 수와 검색 명령의
wall time을 기록한다. 같은 입력에서 비교하는 기준·후보 kfind의 검색 stdout이 같은지도
검증한다. 종료 코드 2는 불완전 검색으로 별도 집계하고 성공 실행으로 합산하지 않는다.
전체 파일의 모든 출현을 gold로 간주하지 않으며, 품질 confusion matrix는 기존에 검토된
excerpt와 span에서만 raw와 contract-adjusted를 함께 보고한다. 별도 contract review가
없으면 두 값을 같게 두고 review 0건을 명시한다.

Fresh process warm-up 1회 후 5회 이상 측정하며 binary·source·fixture checksum과
정확한 argv를 JSON에 보존한다. 이는 검색 단계의 재현 가능한 작업 평가이며 사람의
문맥 판단 시간, 토큰 비용이나 최종 코드 수정 성공률을 측정한 것으로 해석하지 않는다.

## 코드 작업 수행 평가

코드 작업 평가는 고정 revision의 수정 전 입력에서 검색, 파일 열람, 수정, 원본 테스트의
실패·성공까지 기록한다. 같은 과제의 검색 조건마다 독립된 입력 복사본을 사용한다.
일반 검색 조건에도 어간·동의 표현·식별자 질의와 후속 검색을 허용하며, kfind 조건은
형태 검색에 kfind를 사용하고 정확한 문자열·식별자 검색에 일반 도구를 함께 쓸 수 있다.

과제별 요구사항과 검증 명령을 수행 전에 고정하고, 원본 테스트·검증기를 수정해 성공을
만들지 않는다. 검색 결과 유무와 작업 완료 여부를 구분한다. 검색·열람 횟수, 실제 반환
byte 수, 도구 실행 시간, 최종 patch와 검증 출력을 원본 기록에 보존한다.
도구 실행 시간에는 모델의 판단 시간이나 호출 간 대기 시간이 포함되지 않는다.

동일 에이전트의 순차 수행은 앞선 조건의 답을 알게 되는 비맹검 pilot이다. 실행 순서를
교대하고 사전 파일 열람 여부를 공개한다. 기록된 작업 성공은 보고할 수 있지만 독립적인
모델 성공률 비교로 해석하지 않는다. 검색 명령이나 patch의 재실행은 재현 검증이며 새로운
에이전트 trial로 세지 않는다. 측정하지 않은 모델 token·비용은 수치로 추정하지 않는다.
