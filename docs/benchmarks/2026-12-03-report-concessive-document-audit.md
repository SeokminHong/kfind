# 양보 인용 축약형과 전체 문서 검색

기준선 `f2f9c28d18848c4f128ae07ee1a42e2c3a028fe4`, 후보 `5fba4955d53da107ad61bae83b43445cda8bd20a`.
국립국어원 한국어기초사전에서 [ㄴ대도](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=85811),
[는대도](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=85812),
[대도](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=79039),
[래도](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=79040)의 결합 조건을 확인했다.
기준선은 `운` 앵커 뒤에 평서 인용 축약형 `대`를 소비했다. 어미 검증이 `도`를 남겨 Smart 어절 경계에서 후보가 탈락했다.
후보는 기존 평서·명령 축약형 경로에서 `도`를 소비하고 지정사의 `래도`를 별도 연결형으로 검증한다.

## 원문과 판정

마지막으로 계산한 220개 본문 문단은 총 59,569 UTF-8 바이트다. 자료별 HTML을
`dongbaek.html`, `unsu.html`, `hunmin.html`, `hunbeop-articles.html`로 저장한다.

| 원문 | 문단 | 바이트 | 문서·질의 | 표적 |
| --- | ---: | ---: | ---: | ---: |
| [동백꽃](https://ko.wikisource.org/w/index.php?title=%EB%8F%99%EB%B0%B1%EA%BD%83&oldid=465103) | 87 | 16,562 | 2 | 6 |
| [운수 좋은 날](https://ko.wikisource.org/w/index.php?title=%EC%9A%B4%EC%88%98_%EC%A2%8B%EC%9D%80_%EB%82%A0&oldid=468924) | 82 | 24,674 | 3 | 33 |
| [훈민정음](https://ko.wikipedia.org/w/index.php?title=%ED%9B%88%EB%AF%BC%EC%A0%95%EC%9D%8C&oldid=42862700) | 23 | 13,880 | 2 | 9 |
| [대한민국헌법 조문 발췌](https://www.law.go.kr/LSW/lsLinkCommonInfo.do?lsJoLnkSeq=1016210341) | 28 | 4,453 | 3 | 19 |

[입력 생성기](../../tools/morph-compare/real_corpus/natural_standard.py)는 텍스트 체크섬을 확인하고
검색 결과를 열기 전에 확정한 문서·질의 10건의 전체 반환 범위를 재생성한다.
첫 기준선의 누락을 구현에 사용했으므로 이 자료는 회귀군으로 관리한다. 법령 평가는 링크에서 가져온
조문 본문에 한정된다. 표본은 문학 두 편, 백과 한 편과 법령 발췌여서 품사·문체의 모집단을 대표하지 않는다.

`[가-힣]+(대도|래도)`로 이 네 원문과 고정 Kaist·KSL, 한국어 Pro Git·MDN JavaScript
가이드·Python 문서의 로컬 사본을 검색했다. 용언의 평서 인용으로 읽히는 자연 표준 어절 2건
(`운대도`, Kaist 훈련 `MH2_0091-s123`의 `바라본대도`)과 붙여 쓴 `죽었대도그래`,
KSL의 `못하든대도`를 원문에서 대조했다. 자연 표준 2건 모두 기준선에서 누락됐으며 후보에서
명시 품사 및 무품사 Smart로 전체 범위를 반환했다. Kaist 문장의 범위는 27–42다.
KSL의 오류는 원 데이터도 Typo로 표시한다. 역사적 붙여쓰기의 두 번째 `죽다`는 별도 어절 경계
문제로 남았다. 통제 문장에서는 받침 유무와 ㄹ 탈락, 형용사, 과거·추측·높임, 명령, 지정사와
부정 지정사를 점검했다. 적법한 배경 연결 `읽는데도`와 잘못 결합한 음성 네 건도 확인했다.

### 전체 반환 범위

Raw는 동결한 UTF-8 범위에 대한 완전 일치다. Reviewed는 반환의 문맥을 읽은 판정이며 이
자료의 Raw 판정과 같다. 계약 보정에서 양쪽에 공통인 `울렸다` 1건을 양성으로 재분류했다.
기본 확장은 `울다`에서 사전에 등재된 `울리다`로 이어지고 같은 품사의 동형 용언은 음의
전달과 울음의 의미를 구분하지 않는다. User Intent에서는 울음이라는 질의 의도에 따라
`울렸다`를 추가 반환으로 본다. `더러운` 내부의 `운`은 Raw와 계약 보정 모두 추가 반환이다.
두 구간은 각각 UTF-8 7,571–7,580과 17,495–17,498이다.

| 방식 | 기준 Raw TP/FP/FN · P/R/F1 (%) | 후보 Raw TP/FP/FN · P/R/F1 (%) | 기준 계약 TP/FP/FN · P/R/F1 (%) | 후보 계약 TP/FP/FN · P/R/F1 (%) |
| --- | --- | --- | --- | --- |
| 명시 품사 Smart | 66/2/1 · 97.06/98.51/97.78 | 67/2/0 · 97.10/100/98.53 | 67/1/1 · 98.53/98.53/98.53 | 68/1/0 · 98.55/100/99.27 |
| 무품사 Smart | 66/2/1 · 97.06/98.51/97.78 | 67/2/0 · 97.10/100/98.53 | 67/1/1 · 98.53/98.53/98.53 | 68/1/0 · 98.55/100/99.27 |
| 명시 품사 Exploratory | 66/23/1 · 74.16/98.51/84.62 | 67/23/0 · 74.44/100/85.35 | 67/22/1 · 75.28/98.53/85.35 | 68/22/0 · 75.56/100/86.08 |

범위를 단위로 자유롭게 반환하는 검색이라 가능한 음성 범위의 개수는 정의하지 않는다.
문서·질의 단위의 음성 3건을 따로 세면 Smart는 양쪽 TN 3, FP 0이고 Exploratory는
양쪽 TN 1, FP 2다. 각 모드에서 달라진 전체 반환은 `운대도` 23,390–23,399 한 건이다.
Exploratory의 기존 복구 21건은 표준 원문에 대한 추가 반환이며 자연 오류 복구 재현율에 포함하지 않는다.

## 성능과 재현

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Python 3.14.8,
Node 26.11.1에서 동일한 [Full POS·성분 자원](../../data/generated/README.md)과
`data/enriched/predicates.tsv`를 사용했다. SHA-256은 각각
`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`,
`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`,
`c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03`이다.

```sh
python3 tools/morph-compare/real_corpus/natural_standard.py "$html_dir" > "$document_input"
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
scripts/benchmark-run.sh run --name report-concessive -- \
  python3 tools/morph-compare/measure-smart.py "$input" "$output" \
  --baseline "$baseline_runner" f2f9c28d "$full_pos" "$component" "$predicates" \
  --candidate "$candidate_runner" 5fba4955 "$full_pos" "$component" "$predicates"
```

양쪽 revision에서 빌드한다. 전체 문서 입력 SHA-256은 `24ac150f53bae72bae3863546139cc42f63ed8c7028926960b6e4cd0962e06f1`이다.
UD 입력은 [같은 5,035행 변환](2026-12-03-enumerative-quotative.md#실행-성능)을 사용했으며
SHA-256은 `cc93f8adb2f9b640927bcb4d0fe01b9a23d76c5f720f6229c23064dbfd05008f`다.
기록한 각 전체 범위는 `boundary full-pos smart`, `untagged full-pos smart`,
`robustness full-pos exploratory`에 입력을 그대로 넣어 비교했다.

새 프로세스 예열 1회 후 교대 순서로 5회 측정한 중앙값 [최소, 최대]다.

| 입력·실행 | 초기화 ms | 건/s | p95 ms | 최고 RSS KiB |
| --- | --- | --- | --- | --- |
| UD 기준 | 63.168 [62.911, 63.601] | 19,622.1 [19,496.4, 19,899.5] | 0.1323 [0.1320, 0.1341] | 74,240 [73,984, 74,448] |
| UD 후보 | 62.670 [62.505, 63.082] | 19,940.1 [19,784.2, 19,979.6] | 0.1315 [0.1312, 0.1323] | 74,256 [74,192, 74,640] |
| 전체 문서 기준 | 63.584 [63.281, 65.995] | 3,138.6 [2,950.3, 3,210.1] | 0.8776 [0.8644, 0.9300] | 63,920 [63,760, 64,016] |
| 전체 문서 후보 | 64.348 [62.372, 66.039] | 3,202.9 [2,939.0, 3,288.9] | 0.9038 [0.8460, 0.9717] | 63,936 [63,872, 64,000] |

UD는 처리량 +1.62%, p95 −0.60%이며 전체 반환 배열이 같다. 전체 문서는 처리량 +2.05%,
p95 +2.99%이며 실행 범위가 겹친다. 전체 문서의 p95는 질의 10건의 가장 느린 실행으로 정해진다.
표는 Full POS Smart의 비용을 다룬다. WASM 실행, 대용량 원문과 외부 분석기의 비용은 별도의
측정 단위다.
