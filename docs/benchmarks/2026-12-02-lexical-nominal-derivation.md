# 용언 활용과 사전 파생 명사의 검색 범위

기준은 `c3401169065d6df4d65c3fe0820fb1eef8e0b05f`, 후보의 제품 및 실행기 코드는
`ca7db691579d605dca42c3223d43b9bca8c5488a`이다. 표준국어대사전 436,578항목의
명사 표제어와 어원을 대조했다. 현대 표제어에 어간과 `-음`을 분절해 적고,
어원에 같은 어간의 직접 명사 파생을 기록하며, 원천에 일반어 용언이 있는
관계 세 건을 확인했다. 표제어·품사·파생 형태로 중복을 제거하면 `울다 → 울음`과
`얼다 → 얼음` 두 건이다. [동결한 사전 원천](../../data/SOURCES.toml) · [원천 ID](../../data/enriched/REPORT.tsv)

생산적 명사화 `욺`, `얾`, `먹음`, `앎`, `삶`과 조사 결합은 Inflection에서
확인했다. 보강 용언 자원을 사용한 Derivation은 사전 파생 명사를 추가로
검색한다. 동일한 명사 경계와 조사 규칙을 적용하므로 `울음을`, `얼음의`의
전체 범위를 반환한다. 사전의 동형 명사 `얼음(乻音)`처럼 표기와 품사가 같은
뜻풀이의 구분은 의미 분석의 범위다. [국립국어원 명사형과 파생 명사](https://www.korean.go.kr/front/mcfaq/mcfaqView.do?mcfaq_seq=5630&mn_id=)

## 자연 원문과 범위

고정 영화 리뷰 167작업을 자동·명시 품사와 NFC·NFD로 재실행했다. 원래 정답과
계약 정답을 보존했다. 표의 순서는 TP/FP/TN/FN과 P/R/F1(%)이다.

| 정책 | 품사 | 원래 행렬 · P/R/F1 | 계약 행렬 · P/R/F1 |
| --- | --- | ---: | ---: |
| 기준 두 모드 · 후보 Inflection | 명시 | 67/48/35/4 · 58.26/94.37/72.04 | 67/48/35/4 · 58.26/94.37/72.04 |
| 기준 두 모드 · 후보 Inflection | 자동 | 67/67/16/4 · 50.00/94.37/65.37 | 67/39/16/4 · 63.21/94.37/75.71 |
| 후보 Derivation | 명시 | 71/52/31/0 · 57.72/100.00/73.20 | 71/52/31/0 · 57.72/100.00/73.20 |
| 후보 Derivation | 자동 | 71/71/12/0 · 50.00/100.00/66.67 | 71/43/12/0 · 62.28/100.00/76.76 |

네 음성 행의 `울음을`은 사전 파생 명사다. 네 양성 행의 `엄청 울음`과
같은 구어 표기는 생산적 명사형으로 쓰려면 `욺`이 맞다. 이들 반환은 어휘
확장의 결과로, 표준 활용 누락을 고친 근거나 복구 규칙의 성과로 쓰지 않는다.
두 품사 모드의 총 16작업에 새 범위가 생겼고 기존 반환 손실은 없었다.
[고정 영화 리뷰와 정답 계약](2026-12-02-contextual-independent-movie-reviews.md)

NSMC test에서 `울음|얼음`을 포함한 17행 전체를 별도로 점검했다. 자동·명시
34작업에서 Inflection은 모두 일치했다. Derivation은 NFC 30작업, NFD
28작업에 범위를 추가했다. 독립 리뷰 `6693906`의 `울음에`와 `6644041`의
`얼음의`를 찾았고, `5489940`의 `얼음인데`에서는 기존 명사 검색과 같이
명사 범위를 반환했다. 고유명과 붙임 오류도 포함된 표본이므로 이 수를 정답
회수율로 사용하지 않는다. `9416528`의 공백 없는 비표준 문구에서는
NFD 분석이 기존 창 한도에 닿았다. 한도 도달 진단과 전체 반환은
`n:얼음`과 `v:얼다`에서 같았다. 나머지 32작업의 두 정규화 결과는 일치했다.

원본·교정 양성과 고정 음성 71,941행의 기본 Smart 전체 범위는 같았다.
KSL 500행의 Exploratory 전체 범위와 편집 근거도 같았다. Rust 전체
테스트 839개, 전체 기능·대상 Clippy, 사전 importer 테스트 34개와
분류기 테스트 7개를 통과했다.

## 실행 비용

Apple M1 Max, macOS 26.6.2, Rust 1.97.0, Node 26.11.1,
wasm-pack 0.15.0에서 release Node WASM을 사용했다. 같은 full POS와
compact 성분 자원을 사용했다. 영화 리뷰 334작업은 NFC 자동·명시 품사를
포함한다. Derivation은 같은 입력 뒤에 NSMC test의 대조 34작업을 추가했다.
새 프로세스에서 각 버전을 한 번 예열하고 실행 순서를 교대해 각각 5회
측정했다. 각 작업은 matcher 생성과 전체 범위 검색을 포함한다. 초기화는
파일을 읽은 뒤 `withResources`에서 측정했다. 지연 p95는 컴파일과 검색의
최근접 순위이며, 처리량은 반복문의 해제 비용도 포함한다.

| 지표 | 기준 중앙값 [최소, 최대] | 후보 중앙값 [최소, 최대] |
| --- | ---: | ---: |
| 초기화 ms | 213.47 [213.16, 221.52] | 216.94 [213.09, 218.02] |
| Inflection 작업/s | 2,665 [2,613, 2,693] | 2,617 [2,571, 2,638] |
| Inflection p95 ms | 0.932 [0.916, 0.983] | 0.939 [0.926, 0.985] |
| Derivation 작업/s | 2,494 [2,397, 2,514] | 2,388 [2,336, 2,419] |
| Derivation p95 ms | 0.759 [0.757, 0.844] | 0.775 [0.757, 0.845] |
| 최고 RSS KiB | 269,728 [268,208, 273,632] | 274,480 [273,984, 277,248] |

처리량 중앙값은 Inflection 1.79%, Derivation 4.26% 감소했다. 두 지연
p95의 측정 범위가 겹친다. 최고 RSS 중앙값은 4,752 KiB 늘었다. 같은 Node
프로필의 WASM 크기는 Core 2,555,933→2,558,128 B,
Contextual 2,739,263→2,741,342 B였다. 보강 용언은 43,418→43,550 B다.

입력 SHA-256은 영화 작업 `90ca8533c84601f97931d5ef47bd25b600e98f9a2cda44bcce7fd8bf0e11d2e4`,
NSMC test `8ac9f64052f11dbf6ae0acb5e038f03d90a76f0eda7820cfb3a92d02edfcebda`이다.
full POS, compact, 기준과 후보의 보강 용언 SHA-256은 각 revision의
[`data/SOURCES.toml`](../../data/SOURCES.toml)과 [`data/generated`](../../data/generated)에
기록했다.

```sh
scripts/build-enriched-predicates.sh "$candidate_resources"
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm" \
  --out-name kfind --release -- --locked --no-default-features --features contextual-evidence
node tools/morph-compare/competition/measure-lexical-nominal.cjs \
  "$wasm" "$full_pos" "$component" "$predicates" "$movie_jobs" "$nsmc_test" quality
node tools/morph-compare/competition/measure-lexical-nominal.cjs \
  "$wasm" "$full_pos" "$component" "$predicates" "$movie_jobs" "$nsmc_test" performance
```

WASM 빌드는 기준과 후보 revision에서 실행한다. 기준에서는 동결된 보강 용언을
사용하고, 후보에서는 첫 명령으로 보강 용언을 생성한다. 후보의 실행기에 두
WASM을 각각 같은 fixture와 해당 revision의 보강 용언과 함께 전달한다. 고정 형태 회귀는
[`boundary full-pos smart`](../../tools/morph-compare/README.md#gsdpud-고정-감사-입력)의
사례 ID별 전체 UTF-8 반환 배열을 비교했다.
