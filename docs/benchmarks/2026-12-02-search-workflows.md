# 한국어 검색 워크로드 종합 벤치마크

[기술 조사](2026-12-02-search-technology-survey.md) ·
[설치 및 재실행 명령](../../tools/morph-compare/workflows/README.md) ·
[고정 평가군 전체 표](assets/search-workflows-2026-12-02/quality-tables.md) ·
[기계 판독 보고서](assets/search-workflows-2026-12-02/report.json) ·
[CSV](assets/search-workflows-2026-12-02/summary.csv) ·
[프로세스별 원시 관측 JSONL.gz](assets/search-workflows-2026-12-02/observations.jsonl.gz) ·
[공개 morphology 스냅샷의 원본](assets/search-workflows-2026-12-02/official-morphology.json.gz)

## 측정 환경과 계약

- 공통 비교의 검색 기준은 `8421e161f961cfb32b3076ac1d466bdcb9352f73`입니다.
  Recall-first가 통합된 `f932a2984bfb0207d58026ae13e729c0484579c7`의
  머지 큐 소스에서 영향받는 Robust 실행과 배포 프로필을 다시 측정했습니다.
  측정용 작업 트리의 Git tree `982ad1988791f596b6a189d2888141bfe480f744`가
  통합 뒤 벤치마크 브랜치의 tree와 일치함을 확인했습니다.
  초기 기준선 대비 24개 설정·평가군 중 자연 오류의 Exploratory에서만
  반환 범위가 바뀌었습니다.
  [어절 끝 자모 오류의 재현율 평가](2026-12-02-trailing-jamo-recall.md) ·
  [반복 어절 복구 검증](2026-12-02-robust-repeated-verification.md)
  실행기 revision, 리소스와 실행 파일 SHA-256은 각 관측에 따로 기록했습니다.
- Apple M1 Max arm64, 논리 코어 10개, RAM 32 GiB, macOS 26.6.2에서
  Release 빌드를 사용했습니다. 검색 질의는 직렬 실행했습니다. Kiwi는
  분석기 worker 1개, JVM은 `-XX:ActiveProcessorCount=1`입니다.
  프로세스는 독립 워밍업 1회 뒤 5회 실행하고 adapter 순서를 교대했습니다.
  OS 파일 캐시는 통제하지 않았습니다. 환경과 정확한 실행 명령은 raw 관측에 있습니다.
- Canonical은 UD 2.18 Korean-Kaist test의 검토된 표준문 1,000 질의,
  Robust는 Korean-KSL test의 자연 오류 500 질의입니다. 개발 중 교정 및
  문장별 다중 질의 평가는 별도 분모를 사용합니다. Held-out fixture에서
  표시한 정답은 주석한 표적 위치에 고정됩니다. 질의·문서 적중과 표적
  overlap을 집계하고, 주석한 전체 occurrence의 exact span은 의도 fixture에서 평가합니다.
- 표면 검색, 표제어·품사 분석 검색, Nori의 term union, kfind 규칙형
  matcher는 검색 의미가 다릅니다. Nori의 coarse POS 생략과 literal의
  활용 미지원은 설정 정보입니다. 서로 다른 검색 의미의 후보는 하나의 순위로
  합치지 않습니다. API가 지원하지 않는 복합 질의는 집계의 제외 목록에 있습니다.
- kfind 확장은 `literal`, `inflection`, `derivation`이며
  `smart`, `token`, `any`는 경계 정책입니다.
  Strict gold는 품질 판정 방식입니다.
  Frame Precision은 구조 판정과 predicate frame을 사용하는 경로입니다.
  현재 API는 Frame만 단독으로 켜거나 각 Robust 규칙과 edit budget을
  개별 설정하는 옵션을 제공하지 않습니다. Robust 규칙별 반환 개수는 raw에 있습니다.

## 형태 검색 품질과 질의 비용

판정은 raw와 contract-adjusted를 모두 기록합니다. Canonical의 계약
검토는 3건이며 정렬 오류 1건을 음성으로 교정하고 비표준 입력 2건을
제외합니다. Robust는 별도 계약 검토가 0건이라 두 지표가 같습니다.

Canonical의 kfind inflection/any는 500개 표적 중 490개를 찾고
음성 500개 중 7개를 반환했습니다. Smart는 486개를 찾고 음성 반환은
0개였습니다. Derivation은 이 표본에서 Smart보다 두 표적을 더 찾고
음성 반환 0개를 유지했습니다. Token의 표적 회수는 395개였습니다.

같은 Canonical의 명시적 표제어·품사 분석 경로에서 Garu 0.15.3은
415/500, Kiwi 0.25.1은 412/500, KOMORAN 3.3.9는 394/500,
MeCab-ko 1.0.3은 391/500, Lindera 7.3.0은 390/500을 회수했습니다.
5개 모두 이 음성 평가에서 반환 0개였습니다. Nori의 기본 토큰
합집합은 377/500 회수와 음성 반환 2/500을 기록했습니다.

| 외부 분석 경로 | 초기화 (ms) | 문서 처리 (ms) | 질의 p50 (µs) | Peak RSS (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Kiwi 0.25.1 | 1,018.3 | 286.5 | 2.04 | 595.5 |
| MeCab-ko 1.0.3 | 7.7 | 26.3 | 2.08 | 94.9 |
| Lindera 7.3.0 | 77.1 | 21.9 | 2.21 | 81.4 |
| KOMORAN 3.3.9 | 1,077.9 | 580.7 | 2.13 | 462.3 |
| Garu 0.15.3 | 63.8 | 797.3 | 2.38 | 133.3 |
| Lucene Nori 10.6.0 | 86.4 | 415.3 | 26.25 | 165.0 |

Canonical의 고유 문서를 한 번 처리한 비용입니다. Lindera와 KOMORAN의
문서 처리는 worker가 보고한 분석과 token 반환의 inclusive 시간,
Nori는 분석을 포함한 index insert 시간입니다. 별도의 bridge,
원문 좌표 투영, index commit 및 process 전체 시간도 raw에 있습니다.

자연 오류 500건에서 Smart 기준선은 양성 197/250, 음성 반환 0/250이었습니다.
Exploratory는 211/250과 음성 반환 1/250으로 각각 14건, 1건 증가했습니다.
자모 복구 통합 직전의 Exploratory와 비교하면 양성 2건을 더 찾았습니다.
Any는 233/250과 음성 반환 6/250을 기록했습니다. Conservative와
Syntax·Frame Precision의 해당 집계는 Smart와 같았습니다.

| 자연 오류 조건 | TP / FP / FN / TN | p50 / p95 (µs) | Peak RSS (MiB) |
| --- | ---: | ---: | ---: |
| Smart | 197 / 0 / 53 / 250 | 26.7 / 135.5 | 62.91 |
| Robust Off | 197 / 0 / 53 / 250 | 31.1 / 144.9 | 63.11 |
| Conservative | 197 / 0 / 53 / 250 | 33.5 / 149.7 | 63.19 |
| Exploratory | 211 / 1 / 39 / 249 | 53.5 / 595.8 | 66.02 |
| Any | 233 / 6 / 17 / 244 | 8.9 / 86.9 | 62.53 |
| Syntax | 197 / 0 / 53 / 250 | 30.7 / 158.1 | 62.83 |
| Frame | 197 / 0 / 53 / 250 | 28.8 / 159.3 | 84.73 |

Exploratory의 Robust Off 대비 비용은 p50 +22.4 µs, p95 +450.9 µs,
RSS +2.91 MiB였습니다. Frame은 Smart 대비 RSS +21.83 MiB였습니다.
공통 지원 범위의 의도 fixture 31건에서 Smart·Syntax·Frame은
정확 원문 범위 TP/FP/FN 44/21/2로 같았습니다. Any는 45/33/1이었습니다.
이 fixture의 별도 계약 검토는 0건입니다.

기존 사이트 스냅샷과 새 Canonical 1,000건은 989 case ID를 공유했고,
query matrix는 2,592건에서 2,604건으로 바뀌면서 2,586 ID를 공유했습니다.
Robust 500건은 입력 SHA-256까지 같았습니다. 과거 사이트 수치 변화에는
fixture와 분석기 갱신이 모두 포함됩니다. 버전만 바꾼 대조는 같은
원문과 워커에서 실행한 비교를 사용합니다.

같은 Apple arm64와 Python 런타임에서 Kiwi 0.23.2/모델 0.23.0에서
0.25.1/모델 0.25.0으로 바꾸면 Canonical·query matrix·Robust의 표적 적중이
각각 7·8·10건 줄었습니다. 음성 반환은 세 평가 모두 같았습니다.
전체 프로세스 시간 중앙값은 각각 8.4%, 9.0%, 16.3% 낮았습니다.
바뀐 라이브러리와 모델의 영향을 개별적으로 계측한 값은 아닙니다.

같은 Linux arm64 컨테이너의 Python 3.12.13으로 이전 wheel을 재실행했습니다.
MeCab-ko 1.0.2와 1.0.3은 1,000개 Canonical 질의에서 raw와 보정
confusion matrix가 같았습니다. 처리량 중앙값은 각각 10,460과
10,743 cases/s였습니다. 같은 컨테이너에서 Kiwi의 Canonical 회수
감소 7건도 재현됐습니다. [이전 버전 컨테이너 관측](assets/search-workflows-2026-12-02/container-legacy.json)

Strict gold는 927개 기본 검사 중 `일을 해가며 배운다.`의
`하다` 반환 1건에서 실패했고 GSD·PUD를 포함한 별도 범위 검사의
차이도 출력했습니다. Release의 reviewed-differences 모드는
기존 검토표를 그대로 사용해 종료 코드 0을 반환했습니다.
[Strict 원본](assets/search-workflows-2026-12-02/strict-gold.log.gz) ·
[Reviewed 원본](assets/search-workflows-2026-12-02/reviewed-gold.log.gz)

![Canonical precision과 recall](assets/search-workflows-2026-12-02/canonical-precision-recall.svg)
![Robust recall과 지연](assets/search-workflows-2026-12-02/robust-latency-recall.svg)
![Native 모드의 Robust F2 Pareto](assets/search-workflows-2026-12-02/pareto-f2.svg)
![Robust와 Precision의 비용 변화](assets/search-workflows-2026-12-02/feature-ablation.svg)

### 자연 오류 평가의 자원과 판정 단위

2.0.0 준비에서 `cfd5e4dac3dd13b094f6fcf90718113474a4c7df`의 두 실행기를
대조했습니다. Korean-KSL 2.18의 500행(양성·음성 각 250행)은 SHA-256
`6bfa1c00d1d4469742d100099eab3a4d6d0d679d2ed147cda1ca2e980a64e282`
으로 같았습니다. 두 실행 모두 명시 품사, Inflection, Smart, canonical
정규화, Robust 기능, 같은 full POS와 compact 성분 자원을 사용했습니다.
전용 실행의 `full-pos` 설정은 보강 용언 TSV
`67e99dc49c8d74d7584b370d1ca26e2e07e30ad5dce9391a7615734fadcc668e`
도 로딩합니다. 종합 native 설정은 이 선택 자원 없이 실행합니다.
전용 실행에 헤더만 있는 유효한 TSV를 전달해 이 요인만 통제하자
Off·Conservative·Exploratory 각각 500행의 전체 반환 범위가 종합 실행과
일치했습니다. 종합 실행의 예열과 실측 양쪽에서 일치했습니다.

양성은 표적과 겹치는 반환이 하나 이상 있으면 적중하고 음성은
해당 원문에 반환이 하나라도 있으면 오탐입니다. 여러 반환은 각각의
원문 범위로 대조한 뒤 행의 판정은 한 번 집계합니다. 문서 적중은
표적과 겹치지 않는 반환도 세며, 정확 범위 적중은 시작과 끝이 모두
맞아야 합니다. 계약 보정은 0건으로 raw와 contract-adjusted가 같습니다.

| 실행 자원 | 정책 | TP / FP / TN / FN | P / R / F1 (%) | 양성 문서 적중 | 양성 정확 범위 |
| --- | --- | ---: | ---: | ---: | ---: |
| full POS·compact | Off / Conservative | 197 / 0 / 250 / 53 | 100.00 / 78.80 / 88.14 | 204 | 132 |
| full POS·compact | Exploratory | 211 / 1 / 249 / 39 | 99.53 / 84.40 / 91.34 | 218 | 147 |
| full POS·compact·보강 용언 | Off / Conservative | 199 / 0 / 250 / 51 | 100.00 / 79.60 / 88.64 | 206 | 134 |
| full POS·compact·보강 용언 | Exploratory | 212 / 1 / 249 / 38 | 99.53 / 84.80 / 91.58 | 219 | 148 |

네 사례에서 범위가 달라졌습니다. 전부 양성이며, 표는 오프셋을
UTF-8 바이트로 표시합니다. `[]`는 전체 미반환입니다.

| 사례 ID | 질의 | 보강 없음 Off / Exploratory | 보강 사용 Off / Exploratory |
| --- | --- | --- | --- |
| `pos:ud-korean-ksl:KH-C100000-12-4950:11:0` | `v:알아듣다` | `[]` / `[88..103]` | `[88..103]` / `[88..103]` |
| `pos:ud-korean-ksl:KH-A100033-28-2-7:3:0` | `adj:덥다` | `[17..32]` / `[17..32]` | `[]` / `[]` |
| `pos:ud-korean-ksl:ARG-CZH_05_2_14:5:0` | `adj:어렵다` | `[]` / `[]` | `[28..37]` / `[28..37]` |
| `pos:ud-korean-ksl:KL-fi-14-7:10:0` | `v:보다` | `[]` / `[]` | `[66..75]` / `[66..75]` |

보강 없이 `알아들었어`를 찾은 Exploratory 결과는 한 자모를 바꾼
`알아듣었어`를 검증한 복구 후보입니다. 보강 용언의 ㄷ 불규칙 정보를
사용하면 실제 원문에서 표준 경로가 성립합니다. 같은 반환 범위라도
형태·편집 근거가 다를 수 있으므로 이 결과를 복구 규칙 채택의 근거로
사용하지 않습니다.

공식 사이트와 릴리스 노트에서 대표 복구 품질을 제시할 때는
배포 자원을 함께 로딩한 전용 평가의 최종 revision 결과를 사용합니다.
종합 비교는 각 설정의 자원과 채점 단위를 밝혀 같은 조건에서 기록합니다.
[전용 평가와 실행 명령](2026-12-02-recall-first-audit.md#재현) ·
[종합 실행 명령](../../tools/morph-compare/workflows/README.md#실행)

## 반복 검색과 영구 색인

Korean-Kaist test의 자연 문장에서 102,399 UTF-8 bytes, 846 문서를
골라 준비된 혼합 질의를 100회 실행했습니다. 단계별 그래프는 직접
관측한 준비 비용을 보여 줍니다. 아래 메모리는 프로세스 peak RSS이며
인덱스 크기의 SQLite 수치는 원문을 포함합니다. Lucene은 별도 원문을
저장하지 않고 offset과 검색 토큰을 저장합니다.

| 경로 | 준비된 질의 중앙값 (µs) | Peak RSS (MiB) | 인덱스 (bytes) |
| --- | ---: | ---: | ---: |
| Python 원문 스캔 | 178.75 | 25.30 | — |
| Python 리터럴 정규식 | 1,292.50 | 25.11 | — |
| SQLite trigram 후 원문 확인 | 428.75 | 29.63 | 421,888 |
| Kiwi 분석 캐시 스캔 | 1,009.63 | 594.41 | — |
| Kiwi 메모리 posting | 1.79 | 594.05 | — |
| Kiwi SQLite posting | 17.96 | 593.77 | 991,232 |
| kfind native inflection/any | 484.67 | 63.33 | — |
| kfind native inflection/smart | 728.19 | 63.75 | — |
| kfind Node WASM inflection/any | 1,686.75 | 280.34 | — |
| Lucene Nori postings | 95.46 | 154.13 | 76,123 |

Kiwi 메모리 및 SQLite posting은 분석 캐시 스캔과 같은 범위를 반환했습니다.
원문 SQLite trigram도 원문 스캔과 같았습니다. 다만 짧은 질의는 trigram
후보의 전체 스캔이 필요하기 때문에 100 KiB의 혼합 질의에서 준비된
원문 스캔보다 느렸습니다. 이름이 같은 표제어 질의라도 Nori term union과
kfind의 반환 범위는 다르므로 이 표의 행은 뜻이 같은 비교끼리 해석해야 합니다.

| 영구 색인 | 단일 추가 (ms) | 변경 (ms) | 삭제 (ms) | 100개 추가 (ms) |
| --- | ---: | ---: | ---: | ---: |
| SQLite trigram | 0.84 | 0.65 | 0.58 | 0.85 |
| Kiwi SQLite posting | 0.80 | 0.49 | 0.34 | 4.00 |
| Lucene Nori | 22.91 | 43.11 | 27.53 | 26.58 |

각 쓰기는 commit까지 측정했습니다. 갱신 뒤 이전·새 토큰의 문서 적중과
삭제·일괄 추가 결과를 확인했습니다. 스토리지 상한·서버 설정에 따라
flush와 merge 비용이 달라질 수 있습니다.

누적 질의를 1·5·10·50·100·500·1,000회에서 관측했습니다. Kiwi의
공통 모델 초기화·문서 분석을 제외하고 색인 준비와 실제 질의 시간만
비교하면 100 KiB의 분리 문서·혼합 질의에서 메모리 posting은 1회와
5회 사이, SQLite posting은 10회와 50회 사이에 구축 비용을 회수했습니다.
같은 약 1 KiB 분리 문서에서는 메모리 posting이 같은 구간에 회수했고,
SQLite posting과 원문 trigram은 1,000회까지 각각의 스캔을 앞서지 못했습니다.
공통 준비 비용을 포함한 프로세스별 누적 시간도 따로 보존했습니다.

100 KiB SQLite posting의 구축 중앙값은 30.31 ms, 분석 캐시 스캔 대비
준비 질의 중앙값의 차이는 0.99 ms, 한 문서 변경·commit 중앙값은
0.49 ms였습니다. 같은 분포를 가정하고 모든 변경 비용을 인덱스에
부과하면 질의 Q회와 변경 U회의 누적 비용 경계는
`0.99 × Q ≥ 30.31 + 0.49 × U`입니다. 변경과 읽기가 겹치는
실행은 별도의 SQLite 동시성 표본으로 측정했습니다.

kfind의 [네이티브 SQLite 비교](assets/search-workflows-2026-12-02/native-sqlite.json)는
동일 matcher를 전체 스캔과 후보 후검증에 적용했습니다. 4,096문서
표본에서 복합 질의의 Hybrid 후보는 301문서로 전체 스캔 대비 92.65% 줄었습니다.
최종 적중은 206문서였고 Direct와 동일했습니다. 이 비교는 생성 부하의
직접 스캔을 기준으로 하며, 독립 정답 평가는 위 고정 fixture에 있습니다.

추가 [SQLite 동시성 비교](assets/search-workflows-2026-12-02/sqlite-concurrency.json)는
위키백과의 처음 64문서 2,034,377 bytes에서 `하다`를 각 연결당 8회
실행했습니다. Direct는 연결 1·2·4·8개에서 24.5·45.9·86.5·143.2
queries/s, 기본 후보 adapter는 23.9·42.4·74.5·112.1 queries/s였습니다.
8개 읽기 연결과 별도 WAL writer를 함께 실행하면 각각 141.6과
123.1 queries/s였습니다. 기준 경로와 최종 적중은 모두 질의당
14,137곳으로 같았습니다. 결과가 밀집된 인프로세스 SQLite 사례입니다.
HTTP 검색 엔진과의 동시성 비교에는 이 수치를 사용하지 않습니다.

![직접 관측한 색인과 초기화 단계](assets/search-workflows-2026-12-02/setup-stages.svg)
![문서 규모별 준비된 질의](assets/search-workflows-2026-12-02/document-size.svg)
![RSS와 색인 크기](assets/search-workflows-2026-12-02/memory-and-index-size.svg)
![누적 준비와 질의 비용](assets/search-workflows-2026-12-02/repeated-query-cost.svg)

## 실제 위키백과 원문 규모

2026년 12월 1일 한국어 위키백과 덤프에서 본문 1,073,746,225 bytes,
121,878문서를 추출했습니다. 본문 namespace 0의 wikitext와 원본 revision을
보존하고 redirect는 제외했습니다. [원본 덤프](https://dumps.wikimedia.org/kowiki/20261201/)

실제 부하에는 바이트 예산을 넘지 않는 전체 문서만 넣었습니다.
다음 값은 적중이 0건인 질의 1회입니다. 첫 질의에는 준비와 검색을,
프로세스 시간에는 JSON 전달 및 파싱, 초기화와 반환까지 포함합니다.

| 원문 (bytes) | 문서 수 | Python 원문 첫 질의 / 전체 (ms) | kfind any 첫 질의 / 전체 (ms) |
| ---: | ---: | ---: | ---: |
| 1,018,389 | 28 | 0.28 / 74.94 | 0.93 / 56.56 |
| 10,449,085 | 341 | 3.31 / 183.11 | 9.94 / 117.87 |
| 104,852,399 | 5,827 | 35.86 / 1,143.84 | 106.19 / 707.40 |
| 1,073,740,912 | 121,877 | 481.16 / 12,092.62 | 1,058.04 / 6,362.48 |

가장 큰 부하의 peak RSS는 Python 4.94 GiB, kfind 1.20 GiB였습니다.
이 행은 JSON을 전달하는 전체 프로세스의 수치입니다. 원본 파일을
직접 여는 CLI 경로는 단발 검색 절에서 따로 기록했습니다.

![실제 위키 문서 규모와 프로세스 비용](assets/search-workflows-2026-12-02/wikipedia-scale.svg)

## 배포 크기와 브라우저

네이티브 CLI와 Node WASM은 코어, Robust만, contextual-evidence만,
전체 feature의 Release 빌드를 사용했습니다. 기본 네이티브 CLI
`kfind`는 Core·Contextual에 8,698,992 bytes, Robust·All에
8,702,800 bytes였습니다. 별도 출력되는
`kfind-robust`와 `kfind-contextual-evidence`는 전체 빌드에서
각각 5,668,944와 5,260,880 bytes였습니다.

| WASM 프로필 | 원본 (bytes) | gzip 9 (bytes) | Brotli 5 (bytes) |
| --- | ---: | ---: | ---: |
| Core | 2,555,933 | 889,888 | 765,471 |
| Robust | 2,640,124 | 928,818 | 796,956 |
| Contextual | 2,739,263 | 968,473 | 832,260 |
| All | 2,827,714 | 1,004,025 | 863,245 |

전체 WASM은 Core보다 원본 10.6%, gzip 12.8%, Brotli 12.8% 큽니다.
빌드 시간은 의존성 캐시를 공유한 실제 순차 실행 값이며 각 구성의 독립
cold build 성능으로 해석할 수 없습니다. 외부 사전은 아티팩트 표에 따로 있습니다.

기능을 런타임에서 끈 Node WASM의 10,192-byte 혼합 질의 100회에서
네 빌드 모두 같은 범위를 반환했습니다. WASM 로딩과 JS binding import의
중앙값은 Core 4.22 ms, Robust 4.28 ms, Contextual 4.35 ms, All 4.72 ms였습니다.
준비된 질의 중앙값은 순서대로 296, 307, 302, 309 µs였습니다.

Chrome 158.0.8127.89의 격리 프로세스에서 14,213-byte README를 사용했습니다.
main thread와 Worker 모두 `보다` 검색에서 같은 UTF-16 범위 5개를 반환했습니다.
브라우저 WebAssembly linear memory는 프로세스 RSS와 별도입니다.

| Chrome 경로 | WASM fetch / 컴파일 / 인스턴스 (ms) | 엔진 초기화 (ms) | 첫 검색 (ms) | 준비된 검색 중앙값 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Main thread | 3.7 / 2.2 / 0.4 | 18.8 | 12.7 | 0.2 |
| Worker | 4.1 / 2.3 / 0.3 | 19.2 | 12.8 | 0.2 |

Worker 준비와 201회 실행을 포함한 왕복 중앙값은 86.6 ms였습니다.
두 경로에서 WASM linear memory는 query compile 뒤 3,211,264 bytes,
검색 뒤와 해제 직후 3,407,872 bytes였습니다. localhost에서 압축하지 않은
WASM을 받는 조건이며 인터넷 다운로드 시간과 별도로 해석합니다.

![WASM Release 배포 크기](assets/search-workflows-2026-12-02/wasm-build-size.svg)

## 단발 CLI와 CPU 표본

[ripgrep 16.0.0 비교](assets/search-workflows-2026-12-02/ripgrep.json)는
7개 수동 작성 패턴의 동일한 13.54 MiB 부하에서 실행했습니다. 질의
배치 중앙값은 kfind full-POS any 867 ms, smart 2,697 ms, 활용형을
열거한 ripgrep 67.8 ms였습니다. 이 시간에는 독립 CLI 프로세스 시작과
원문 읽기가 들어갑니다. 수동 작성의 비용과 미열거 활용형은 별도입니다.

100 KiB 연속 문서의 `하다` 200회 Exploratory 검색에서 macOS
스택을 1ms 간격으로 2초 표집했습니다. 말단 프레임에는
`TokenEvidence::collect` 118회, `CommonPathFacts::collect` 111회,
UTF-8 검증 64회, 형태 연속 검증과 메모리 할당·복사가 나타났습니다.
이 표본에서 형태·구조 근거 반환과 원문 확인은 후속 최적화 검토
대상입니다. 표집 전후 전체 결과 범위는 같았으며 wall time은
각각 7.57초와 7.28초였습니다. [원시 스택](assets/search-workflows-2026-12-02/native-stacks.txt.gz)

## 해석 범위

일회성 CLI, 브라우저 초기 검색, 장시간 반복 인덱스 질의는 각기 다른
비용 경로입니다. Apple arm64의 수치를 Linux/x86 서버, 다른 런타임이나
다른 사전으로 외삽할 수 없습니다. 연결한 시험 입력은 원문 범위를
검증할 수 있는 공개 고정 데이터의 표본입니다. 정적 대규모 문서,
라이브 편집 및 서버 쓰기의 별도 측정 범위는 해당 원시 자료에 표시합니다.

장르별 독립 평가에는 소설·커뮤니티·뉴스를 각각 표지한 추가 고정
데이터가 필요합니다. 이번 규모 표는 위키백과·UD 문장·저장소 Markdown을
사용했습니다. 1 GiB는 검색 비용 표본이라 전체 문서의 발생 위치 정답은 없습니다.

외부 HTTP 검색 서버, 학습형 오류 교정 서비스, 순위 기반 지표 및
할당별 계수는 이번 수치 범위 밖입니다. Bareun은 클라이언트까지
설치 확인했으며, 서버 모델·인증·가용성과 요청별 네트워크 비용을
검증할 인스턴스가 없었습니다. 실행한 Nori는 직접 JVM 경로에서 토큰
합집합과 원문 범위를 반환하는 조건입니다.

## 최적화 검토 항목

- 1 GiB no-hit의 첫 질의와 전체 프로세스 시간 차이가 컸습니다.
  CLI·네이티브 API·WASM이 전달받는 문서의 소유권과 JSON 파싱을
  직접 입력 경로에서 구분해 측정할 수 있습니다.
- 100 KiB 밀집 Robust 표본의 스택에서 형태·구조 근거 수집,
  UTF-8 확인, 메모리 복사가 반복됐습니다. 같은 범위와 오류 복구
  근거를 유지하는 변경의 우선 확인 경로입니다.
- SQLite의 희소 복합 질의는 후보를 줄였고, 위키백과의 밀집
  질의에서는 후보 조회의 비용이 남았습니다. 계획 선택을 평가할 때
  query 유형별 후보 축소율과 반환 비용을 함께 대조할 수 있습니다.
