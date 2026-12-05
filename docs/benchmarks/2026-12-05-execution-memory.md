# 실행 작업 공간과 점진적 검색 평가

감사 기준은 `07183a129467bd798ea3a2149247031ba37920a4`입니다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1에서 기준과 개발 중 후보의
`cargo build --locked --release -p kfind-cli` 산출물을 비교했습니다. 양쪽에
[동일한 형태 리소스](2026-12-04-input-regions.md)를 사용했습니다.
최대 RSS는 `/usr/bin/time -l`의 프로세스 최대 상주 크기입니다.

## 최대 상주 메모리와 전체 반환

각 빌드를 한 번 예열한 다음 다섯 번 순서를 바꿔 실행했습니다. 표는 중앙값입니다.
실행 시간은 다른 검증과 겹친 구간의 관측을 포함합니다. 같은 입력의 출력 바이트,
SHA-256과 종료 상태를 비교했습니다.

| 워크로드 | 기준 최대 RSS (MiB) | 후보 최대 RSS (MiB) | 후보 첫 출력 (ms) | 후보 전체 (ms) |
| --- | ---: | ---: | ---: | ---: |
| 256 MiB 여러 줄 Raw Literal count | 265.88 | 8.41 | 216.50 | 218.63 |
| 4 MiB 밀집 Auto Fuzzy+Precise 상세 JSON | 191.80 | 125.91 | 11,538.78 | 12,007.41 |
| 4 MiB 밀집 Text Fuzzy+Precise 상세 JSON | 185.72 | 108.19 | 6,418.82 | 6,730.63 |

![워크로드별 최대 RSS 중앙값](assets/2026-12-05-execution-memory/peak-rss.svg)

여러 줄 Literal은 양쪽 모두 256개 묶음을 집계했습니다. 4 MiB Auto는
689,580,999바이트, Text는 459,617,862바이트의 JSON Lines와 종료 코드 0이
각각 일치했습니다. 동일한 8 MiB Raw Precise 입력에서 116,508개 구와 233,016개
atom의 순서와 범위를 검증했습니다. JSON Lines 279,427,186바이트와 첫 진단
`verification-limit`가 일치했으며 최대 RSS는 85.42 → 85.11 MiB였습니다.
256 MiB Text HTML 주석 JSON은 64.67 → 64.52 MiB였습니다. 정렬한 대형 줄 JSON의
1·2·4·8작업자 후보는 각각 65.58·66.09·66.56·68.20 MiB였으며, 전체 레코드
해시는 기준과 일치했습니다.

[Literal 원시 관측](assets/2026-12-05-execution-memory/literal.jsonl) ·
[밀집 상세 원시 관측](assets/2026-12-05-execution-memory/detail.jsonl)

## 크기 증가와 작업 공간 적용 범위

같은 밀집 Markdown의 count를 크기별로 단회 실행했습니다. 16 MiB 이상에서
감사 기준은 `presentation-limit`를 반환했습니다. 후보는 균형이 맞는 강조와
문장 끝으로 배치의 독립성을 확인한 구간에서 정상 완료했습니다. 양쪽 count는 모두
1이었습니다. 64 MiB Auto 후보는 디코더가 원문을 보유하는 동안 최대 RSS가
176.56 MiB에 도달했습니다.

| 입력 (MiB) | Auto 최대 RSS 기준 → 후보 (MiB) | Text 최대 RSS 기준 → 후보 (MiB) |
| ---: | ---: | ---: |
| 1 | 124.28 → 107.36 | 114.27 → 99.61 |
| 4 | 186.25 → 111.05 | 174.67 → 98.36 |
| 16 | 128.13 → 120.03 | 114.41 → 98.75 |
| 64 | 174.19 → 176.56 | 167.48 → 97.73 |

[크기별 원시 관측](assets/2026-12-05-execution-memory/scaling.jsonl) ·
[최상위 HTML 주석](assets/2026-12-05-execution-memory/root-comment.json) ·
[정렬 병렬 출력](assets/2026-12-05-execution-memory/ordered.json) ·
[밀집 Raw Precise](assets/2026-12-05-execution-memory/raw-precise.json)

64 MiB 작업 공간 배분은 작업자 수, Markdown 파서의 지역 비용 추정과 출력
대기열 몫을 조절합니다. 미확정 디코딩 구간, 연속 주석의 표현 자료, 개별 결과의
최대 증거 크기에는 추가 계측과 상한 적용이 필요합니다. 기준에서 완전히 파싱한 긴
인라인 링크를 지역 경계에서 자르면 링크 목적지가 Text 결과로 나옵니다. 독립성을
확인할 수 없는 기존 4 MiB 파싱 범위에는 전체 해석을 유지해 이 반환 차이를 막습니다.
이 조건에서는 파서의 실제 할당을 작업 공간 목표 안으로 제한하는 작업이 남습니다.

### Auto 진행점과 미확정 입력 상한

초안 PR의 `5f74a08140ba6490b04196c122b2ef86f322414b` 빌드와 디코더 상한 및 Auto 진행점을 적용한
중간 빌드를 같은 장비와 리소스로 비교했습니다. 표는 프로세스별 단회 관측입니다.
중간 빌드의 바이너리 SHA-256은 `2b361ff6ef4ab160921eaf0cf5a7fc369c93e6e19e04e3d8712646a5b79f8efd`입니다.

| 밀집 Auto 입력 (MiB) | 초안 최대 RSS (MiB) | 중간 빌드 최대 RSS (MiB) | 초안 전체 (초) | 중간 빌드 전체 (초) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 106.58 | 99.36 | 2.42 | 2.96 |
| 4 | 110.50 | 98.38 | 8.52 | 8.53 |
| 16 | 125.11 | 103.69 | 31.94 | 34.28 |
| 64 | 172.97 | 104.95 | 128.27 | 147.13 |

![입력 크기에 따른 밀집 Auto 검색의 최대 RSS](assets/2026-12-05-execution-memory/decoder-scaling.svg)

모든 Auto 행에서 `1\n`, 종료 코드 0, 진단 없음이 일치했습니다. 64 MiB 실행에서
최대 RSS는 39.3% 줄었고 전체 시간은 14.7% 늘었습니다. RSS는 프로세스 전체를 포함합니다.
Text의 1·4·16·64 MiB 최대 RSS는 초안의 98.30·100.20·100.14·98.42 MiB에서
중간 빌드의 97.47·96.91·96.08·100.63 MiB로 변했습니다. 이 네 행의 출력과 종료 상태도 일치했습니다.

`d3cb564f` 빌드와 초안의 단회 비교에서 4 MiB Auto 상세 JSON 689,580,999바이트와
Text 상세 JSON 459,617,862바이트의 전체 SHA-256과 종료 상태가 일치했습니다.
두 실행의 후보 최대 RSS는 각각 115.02 MiB와 110.34 MiB였습니다.
256 MiB 여러 줄 Raw Literal count도 256으로 일치했고 후보 최대 RSS는 8.72 MiB였습니다.
같은 코드 커밋의 64 MiB Auto 재실행은 최대 RSS 105.22 MiB, 전체 139.38초였습니다.
입력 SHA-256, count 1, 종료 코드 0, 진단 없음이 앞선 비교와 일치했습니다.

별도 단위 검사에서 디코더가 작은 배정량을 채운 뒤 안전한 경계를 찾으면 원문을
해제하고, 경계 없이 입력이 더 있으면 오류를 반환하는 동작을 확인했습니다.
상세 후보 생산, 문맥 보존과 직접 전달의 예약을 포함한 실행 전체 상한의 검증은 남아 있습니다.

[초안과 중간 빌드의 크기별 원시 관측](assets/2026-12-05-execution-memory/decoder-scaling.jsonl) ·
[`d3cb564f` 상세 JSON 및 Literal 원시 관측](assets/2026-12-05-execution-memory/decoder-output.jsonl) ·
[`d3cb564f` 64 MiB Auto 원시 관측](assets/2026-12-05-execution-memory/decoder-auto64.json)

## 반환 회귀

고정 검색 12,408건에서 전체 반환 해시와 검증 상태, 원래 정답과 계약 보정 지표가
일치했습니다. 독립 두벌식은 오류 2,610건과 정상 12건의 전체 범위와 평가 결과가
일치했습니다. 자연 교정 66건의 세 정책 출력도 비교했습니다. 현재 재현 가능한 지역
입력 5,040개의 좌표 해시는 `d0575fb305b51faf1b2c493d7ddd396aa974b2dbdd3179d2aef27ccd9efcd189`입니다.
지역 입력은 [현재 평가 조합](assets/2026-12-04-input-regions/locality.mjs)을 사용했습니다.

복합 Markdown 46,001개는 파일, stdin, 형식 힌트 유무를 달리한 Node WASM 입력에서
UTF-8 좌표와 원문 조각이 일치했습니다. Raw와 Auto에서 1,000,001개를 일반 출력과
설명, JSON Lines로 열거했습니다. 느린 소비자로 정렬 파일 여덟 개의 전체 출력과 원문
보존을 대조했습니다. 파일과 stdin의 범위·인코딩·출력 조합 48개가 일치했고 임시 파일을
열 수 없는 경우 입력 오류를 반환했습니다. 이 보고서의 비교에는 개발 중 산출물이 포함됩니다.

[1,000,001개 결과의 원시 관측](assets/2026-12-05-execution-memory/enumeration.json)

`d3cb564f` 코드의 재평가에서 고정 검색 12,408건, 독립 두벌식 2,622건, 자연 교정 66건의
범위, 상태와 평가 지표가 저장된 관측과 일치했습니다. 지역 비교 5,040건의 좌표 해시도
일치했습니다. 복합 Markdown 46,001개의 파일·stdin·Node WASM 좌표 해시는
`25388c183bdeba2b7ce529fc751248a8830556170d8a5a621d72beb72dd9e1dc`였습니다.
로컬 Chrome과 Node에서 이모지가 앞선 복합 Markdown의 UTF-16 범위 5–22와 불연속
조각 5–8, 10–18, 20–22를 확인했습니다. 두 환경에서 정밀 검증 완료 상태가 일치했습니다.

## 재현

```sh
node docs/benchmarks/assets/2026-12-05-execution-memory/measure.mjs BASELINE CANDIDATE RESOURCE_DIR literal 6
node docs/benchmarks/assets/2026-12-05-execution-memory/measure.mjs BASELINE CANDIDATE RESOURCE_DIR detail 6
node docs/benchmarks/assets/2026-12-05-execution-memory/measure.mjs BASELINE CANDIDATE RESOURCE_DIR scaling 1 1,4,16,64
node docs/benchmarks/assets/2026-12-05-execution-memory/render-rss.mjs
node docs/benchmarks/assets/root-html-comment.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR enumerate
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR wide
```

## 긴 링크 재읽기와 복합 후보 배치

감사 기준 `5347720dc5ad9a478c0d0843b922c106e646111a`와 코드 커밋 `4d5aebcd`의
릴리스 CLI를 같은 장비, 형태 리소스와 입력으로 단회 대조했습니다. 후보 바이너리의
SHA-256은 `721ab1601f8c231ec646e2eb8e1bd694115af1b86c7df398d6d9b2dfc856ce18`입니다.
긴 링크는 작업자 한 명으로 처리했습니다. 감사 기준은 여섯 조건 모두 미확정 입력 한도에
도달해 종료 코드 2를 반환했습니다.

| 입력 | 범위와 질의 | 후보 집계 | 종료 코드 | 최대 RSS (MiB) |
| --- | --- | ---: | ---: | ---: |
| 16 MiB | Text 표시 텍스트 | 1 | 0 | 85.92 |
| 16 MiB | Text 링크 목적지 | 0 | 1 | 85.09 |
| 16 MiB | Auto 링크 목적지 | 1 | 0 | 86.08 |
| 64 MiB | Text 표시 텍스트 | 1 | 0 | 85.95 |
| 64 MiB | Text 링크 목적지 | 0 | 1 | 85.13 |
| 64 MiB | Auto 링크 목적지 | 1 | 0 | 85.91 |

![긴 링크 검색의 최대 RSS](assets/2026-12-05-execution-memory/deferred-link.svg)

새 경로는 최상위 링크나 이미지로 시작하는 영역에서 목적지의 구분자 상태를 유지합니다.
Text는 임시 저장소에서 표시 텍스트 쪽 접두부를 읽습니다. Auto는 전체 원문 좌표를
사용하는 순차 병합에 입력 구간을 다시 공급합니다. 유니코드 재읽기 단위 검사는
요청당 64 KiB와 전체 입력에 추가 64 KiB를 더한 범위 안에서 읽고 일치 좌표를 보존하는지
확인합니다. 닫히지 않은 목적지는 Auto의 Raw 일치를 유지하고 표현 처리 제한을 보고합니다.

4 MiB Auto·Text 상세 JSON은 각각 689,580,999바이트와 459,617,862바이트 전체 해시가
감사 기준과 일치했습니다. 후보 최대 RSS는 Auto 110.67 MiB, Text 101.05 MiB였습니다.
64 MiB 밀집 Auto count는 99.41 MiB, 149.55초였고 count 1과 종료 코드 0을 반환했습니다.
복합 후보 검사는 검증 공간 240 KiB를 주입해 배치 재시도가 실제로 발생하는지,
표준 후보의 계측값이 120 KiB 이내인지, 상세 검색 결과와 상태가 일치하는지 확인했습니다.
복구 자료 예약량은 할당기의 실제 메모리 사용량과 구분합니다.

앞 문맥 30,000줄은 원문 저장소에서 한 줄씩 복원하고, 직접 전달의 작업자 슬롯은
출력 콜백이 소비를 끝낸 뒤 해제합니다. 느린 소비자의 8작업자 정렬 출력 해시와
파일·stdin 대조 48건이 일치했고, 임시 저장에 실패하는 경로를 확인했습니다.

1 MiB 밀집 Markdown 파일 여덟 개의 정렬 count에서 감사 기준과 후보는 파일마다
count 1과 종료 코드 0을 반환했습니다. `--threads 8` 요청에 후보는 복합 후보 배치 공간을
확보해 작업자 네 명을 배정했습니다. 단회 최대 RSS는 181.64 → 123.13 MiB, 전체 실행 시간은
3.48 → 12.81초였습니다. [복합 작업자 배정 원시 관측](assets/2026-12-05-execution-memory/compound-worker-allocation.jsonl)

실행 전체에서 아직 별도 상한 검증이 필요한 자료에는 단일 atom 고급 검증, 복합
선택기의 진행 상태, Raw 병합의 미소비 결과, 개별 상세 결과를 만드는 검증기의 임시
자료가 있습니다. 이 측정은 해당 자료를 포함한 실행 전체 64 MiB 준수의 증거로 사용하지 않습니다.

[긴 링크 원시 관측](assets/2026-12-05-execution-memory/deferred-link.jsonl) ·
[밀집 상세 원시 관측](assets/2026-12-05-execution-memory/bounded-compound-detail.jsonl) ·
[64 MiB 밀집 Auto 원시 관측](assets/2026-12-05-execution-memory/bounded-compound-auto64.json)

## 실행 작업 공간과 병렬 처리량

감사 기준 `5347720dc5ad9a478c0d0843b922c106e646111a`과 후보에서 1,048,572바이트의
동일한 Markdown 파일 8개를 `--fuzzy --precise --sort path`로 검색했습니다. 입력은
`**권핟**을 검증했다. `의 반복이며 질의는 `n:권한 v:검증하다`입니다. 원문과 출력의
SHA-256, 종료 상태, 전체 시간과 첫 출력 시간을 원시 관측에 보존했습니다. 앞선
실행으로 파일 캐시를 예열했습니다. 예산별 표는 계측 빌드의 단회 관측입니다.

| 작업 공간 (MiB) | 활성 작업자 (요청 8) | 최대 RSS (MiB) | 첫 출력 (초) | 전체 (초) | MiB/s | 배치 시도 | 재시도 | 복구 검증 시도 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 4 | 123.08 | 5.33 | 10.07 | 0.79 | 1,400 | 504 | 1,664,208 |
| 128 | 8 | 156.92 | 5.29 | 5.37 | 1.49 | 1,400 | 504 | 1,664,208 |
| 256 | 8 | 183.80 | 3.20 | 3.25 | 2.46 | 392 | 0 | 688,624 |
| 512 | 8 | 185.36 | 3.17 | 3.21 | 2.49 | 392 | 0 | 688,624 |

![작업 공간별 전체 시간, 최대 RSS와 배치 재시도](assets/2026-12-05-execution-memory/workspace-budget.svg)

64 MiB와 128 MiB는 같은 배치·검증량을 각각 네 작업자와 여덟 작업자로 처리했습니다.
여덟 작업자를 유지한 128 → 256 MiB 비교에서 복구 검증 시도는 58.6% 줄었습니다.
최대 배치는 네 예산 모두 65,537바이트였고, 시도한 배치의 바이트 합계는
46,878,680에서 18,081,456으로 줄었습니다. 이 합계에는 Auto의 Raw·표현 경로, 경계
겹침과 재시도가 포함됩니다. 복구 검증 시도는 검증기가 계산한 재작성 검증 요청 수입니다.
예산이 충분하면 동일 후보를 교체할 때 기존 보존 공간을 재사용하고 배치 분할과 재검증을 피합니다.
256 MiB와 512 MiB의 배치와 검증 요청 수가 일치해 256 MiB를 기본값으로 정했습니다.

프로세스 단위 임시 계측을 비활성화하고 여덟 작업자 감사 기준과 256 MiB 후보를
번갈아 세 번 실행했습니다. 전체 시간 중앙값은 3.34 → 3.24초, 최대 RSS 중앙값은
179.44 → 184.53 MiB였습니다. 2작업자 상세 검색은 네 예산과 감사 기준에서
343,662,914바이트의 Auto JSON Lines, 전체 해시, 종료 코드 0과 진단 없음이 일치했습니다.
상세 256 MiB는 첫 출력 2.85초, 전체 5.49초, 최대 RSS 128.05 MiB였습니다.

제품 빌드 `fc0d8176`은 기본 배분으로 감사 기준과 같은 작업자 수에서 비교했습니다.
각 작업자 수를 번갈아 실행한 단회 관측이며 모든 count 출력의 해시와 종료 상태가 일치했습니다.

| 활성 작업자 | 감사 기준 전체 (초) | 후보 전체 (초) | 후보 첫 출력 (초) | 후보 MiB/s |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 16.58 | 16.94 | 2.78 | 0.47 |
| 2 | 10.36 | 10.74 | 2.66 | 0.74 |
| 4 | 5.63 | 5.52 | 2.83 | 1.45 |
| 8 | 3.07 | 2.91 | 2.80 | 2.75 |

작업 공간은 요청에 따라 쓰는 용량입니다. 운영체제가 기록한 최대 RSS에는 공유 리소스,
할당기와 런타임 비용도 포함됩니다. 디코더는 총예산과 별도로 제한된 창을 사용합니다.
Markdown 파서 비용과 일부 후보 보존량은 입력 크기와 구분자 밀도를 바탕으로 계산한
보수적 추정치입니다. 최대 RSS 열은 프로세스의 상주 메모리 관측값입니다.

[예산별 원시 관측](assets/2026-12-05-execution-memory/workspace-budget.jsonl) ·
[8작업자 반복 원시 관측](assets/2026-12-05-execution-memory/workspace-repeat.jsonl) ·
[동일 작업자 수 비교 원시 관측](assets/2026-12-05-execution-memory/workspace-workers.jsonl) ·
[상세 JSON 원시 관측](assets/2026-12-05-execution-memory/workspace-detail.jsonl) ·
[변경 전 예산·작업자 탐색](assets/2026-12-05-execution-memory/workspace-initial-matrix.jsonl)

격리된 작업 트리에서 [계측 패치](assets/2026-12-05-execution-memory/workspace-probe.patch)를
적용한 뒤 `cargo build --locked --release -p kfind-cli`로 계측 바이너리를 빌드합니다.
패치는 예산 주입과 배치 관측을 추가합니다. `repeat`와 `detail`은 아래 환경 변수를
지정하지 않고 실행합니다. 원시 파일의 `threads`는 요청한 작업자 수입니다.
`audit` 행의 예산 필드는 호출 인수이며 감사 바이너리는 자체 실행 배분을 사용합니다.

```sh
KFIND_BENCH_CANDIDATES=1 node docs/benchmarks/assets/2026-12-05-execution-memory/workspace.mjs BASELINE PROBE RESOURCE_DIR probe
node docs/benchmarks/assets/2026-12-05-execution-memory/workspace.mjs BASELINE PROBE RESOURCE_DIR repeat
node docs/benchmarks/assets/2026-12-05-execution-memory/workspace.mjs BASELINE PROBE RESOURCE_DIR detail
node docs/benchmarks/assets/2026-12-05-execution-memory/workspace.mjs BASELINE CANDIDATE RESOURCE_DIR workers
```

```sh
node docs/benchmarks/assets/2026-12-05-execution-memory/measure.mjs BASELINE CANDIDATE RESOURCE_DIR link 1 16,64
```
