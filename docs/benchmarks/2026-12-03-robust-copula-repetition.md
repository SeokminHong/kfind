# 복구 검색에서 체언과 지정사 사이의 음절 반복

기준은 `c3401169065d6df4d65c3fe0820fb1eef8e0b05f`, 후보는
`cdd34541a65797b87909ee010e97554422af7989`이다.
GSD test `test-s285`의 `라인인`은 체언 `라인`과 지정사의 관형형 `인`이
결합한 어절이다. 기존 Exploratory는 마지막 두 음절을 하나로 줄여
정상 범위에 더해 `라인인` 전체를 반환했다. 복구 제안이 보존한 첫 음절까지
원천 체언으로 확인되고 다음 음절부터 어절 끝까지 기존 검증기가 온전한
지정사 활용으로 인정할 때 반복 축소를 보류한다. 두 음절이 서로 다른 문법
성분에 속한다는 증거를 사용한다.
[국립국어원의 지정사 관형형 설명](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=216&pageIndex=1&qna_seq=305499)

회귀는 `라인인`과 `외국인인`의 정확한 체언 범위, 반복 없이 결합한
`직원인`, 실제 반복 오타 `등산산`의 복구 범위와 규칙을 고정한다.
NSMC test 50,000행에서 어절 끝의 `[가-힣]+인인(?![가-힣])`을 찾아
리뷰 네 건을 전수 확인했다. `성인인` 세 건(7548335, 7853071,
8621793)과 `연인인` 한 건(10252337)에서 기존 체언 범위를 보존하고
반복이 확대했던 범위만 제거했다. NFC와 NFD에서 네 건씩 확인했다.
같은 조건의 GSD·KSL test 원문에서는 GSD의 해당 문장만 발견했다.
다른 지정사 어미의 전체 결합 분포는 이번 표본의 범위 밖이다.

## 전체 반환 비교

KSL 500, 작성자 분리 33, 별도 자모 오류 10, train 22, dev 20과
paired 27은 전체 원문 범위와 복구 근거가 같았다. GSD 원문 348행과
교정문 158행에서는 같은 대상의 추가 범위 하나만 사라졌다. 원문은
`118..124`를 유지하고 `118..127`을 제거했고, 교정문은
`117..123`을 유지하고 `117..126`을 제거했다. 복구 검증은 GSD 원문
229→228회, 교정문 16→15회, KSL 500행은 216회였다. Syntax와
Frame을 결합한 KSL 500행의 전체 반환과 편집 근거도 각각 같았다.

표의 값은 TP/FP/TN/FN과 P/R/F1(%)이다. 각 행의 계약 검토 건수는
0이며 raw와 contract-adjusted가 같다. 이 행렬은 후보 Exploratory로
채점했으며, 코드 변경 전후의 문서 단위 행렬에는 차이가 없다.

| 평가 | Raw | Contract-adjusted |
| --- | --- | --- |
| KSL 500 · 정확 범위 | 148/1/249/102 · 99.33/59.20/74.19 | 148/1/249/102 · 99.33/59.20/74.19 |
| KSL 500 · 겹침 | 212/1/249/38 · 99.53/84.80/91.58 | 212/1/249/38 · 99.53/84.80/91.58 |
| GSD 원문 · 정확 범위 | 158/54/136/0 · 74.53/100.00/85.41 | 158/54/136/0 · 74.53/100.00/85.41 |
| GSD 교정문 · 정확 범위 | 158/0/0/0 · 100.00/100.00/100.00 | 158/0/0/0 · 100.00/100.00/100.00 |

GSD 교정문의 정답이 아닌 추가 범위 밀도는 2/158→1/158이었다.
일반 복구 제안 전체를 체언과 지정사 분석 하나로 막는 시제품에서는
KSL의 `띄이지`와 train의 `매우면서` 복구도 사라졌다. 두 결과를
보존하기 위해 반복 축소의 편집 경계만 판정에 사용한다.

## 실행 비용

Apple M1 Max, macOS 26.6.2, Rust 1.97.0에서 같은 full POS, 보강
용언과 compact component를 사용했다. 새 프로세스마다 초기화·질의 컴파일과
전체 검색을 수행했다. 양쪽에서 한 번 예열 후 실행 순서를 교대한 5회
측정의 중앙값 [최소, 최대]이다. RSS는 macOS `/usr/bin/time -l`의
최고 resident bytes를 KiB로 바꿨다.

| 입력 | 지표 | 기준 | 후보 |
| --- | --- | ---: | ---: |
| KSL 500 | 초기화 ms | 62.81 [62.38, 63.47] | 62.74 [62.46, 63.54] |
| KSL 500 | cases/s | 7758 [7552, 7783] | 7756 [7706, 7790] |
| KSL 500 | p95 ms | 0.421 [0.419, 0.435] | 0.426 [0.420, 0.428] |
| KSL 500 | 최고 RSS KiB | 67,344 [67,296, 67,712] | 67,216 [67,200, 67,344] |
| GSD 원문 | 초기화 ms | 62.61 [62.15, 62.98] | 62.59 [62.50, 63.97] |
| GSD 원문 | cases/s | 11,772 [11,463, 11,869] | 11,911 [11,104, 11,950] |
| GSD 원문 | p95 ms | 0.229 [0.220, 0.233] | 0.230 [0.229, 0.248] |
| GSD 원문 | 최고 RSS KiB | 65,904 [65,856, 66,128] | 65,520 [65,520, 65,888] |

KSL과 GSD 원문의 p95 중앙값은 각각 0.97%, 0.70% 늘었고 측정 범위가
겹쳤다. KSL 처리량 중앙값은 0.03% 줄었고 GSD는 1.18% 늘었다.

KSL 500 SHA-256 `6bfa1c00d1d4469742d100099eab3a4d6d0d679d2ed147cda1ca2e980a64e282`,
GSD 원문 `a80d5b63516906ff864627c7b7dad6dfaa5bd45ccc7270bbb4848a76b04d139c`,
GSD 교정문 `38647be520e685a77dba95d5698bcccc3035b05941cfce9eb585d1f7644e85ed`,
보강 용언 TSV `67e99dc49c8d74d7584b370d1ca26e2e07e30ad5dce9391a7615734fadcc668e`를
사용했다. full POS와 compact는 [동결한 사전 원천](../../data/SOURCES.toml)의
생성 규칙을 따랐다.

```sh
cargo build --manifest-path tools/morph-compare/runner/Cargo.toml \
  --bin morph-benchmark-runner --release --locked
env KFIND_FULL_POS_LEXICON="$full_pos" KFIND_ENRICHED_PREDICATES="$enriched" \
  KFIND_COMPONENT_RESOURCE="$component" /usr/bin/time -l \
  tools/morph-compare/runner/target/release/morph-benchmark-runner \
  robustness full-pos exploratory "$fixture" "$output"
python3 tools/morph-compare/recovery/score.py "$fixture" "$off" "$output"
```

겹침 채점에는 `--overlap`을 더했다. 결합 호출의 마지막 인자는
`syntax` 또는 `data/frames/krdict.kfpf`를 사용했다.
