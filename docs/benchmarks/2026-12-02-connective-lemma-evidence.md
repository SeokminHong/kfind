# 모음 연결형의 표제어 근거

기준 revision은 `cef0b52ffc4202078dad2bc19d757df6822cfac0`이다.
종전 국소 분석에서 전체 어절과 품사가 같은 정방향 생성형이 있으면,
원천 분절이 없는 성분 경로도 그 생성형을 관계 근거로 쓸 수 있었다.
후보는 정방향 생성에서 실제 표제어·품사·활용 유형을 보존해
독립된 경로에 붙인다. 원천 성분의 연결 어미를 확인할 수 없는
관계는 미확정으로 남는다.

## 표제어 후보

통제 대조 16건과 그 자료에 사용하지 않은 표제어군의 Kaist
원문 12건에서 표적 범위와 표제어를 실행 전에 고정했다.
아래의 후보 수는 표적에서 정답 외에 보고한 표제어·품사 쌍 수다.
문장에 따라 적용할 수 있는 다른 해석도 여기에 포함된다.

| 근거 | 통제 정답 포함 | 통제 추가 후보 | Kaist 정답 포함 | Kaist 추가 후보 |
| --- | ---: | ---: | ---: | ---: |
| 정방향 활용 | 13/16 | 7 | 3/12 | 2 |
| 원문에 정렬된 사전 어간과 어미 | 4/16 | 8 | 8/12 | 3 |
| 두 경로 합산 | 16/16 | 15 | 11/12 | 5 |
| 원천 MeCab의 모음 연결형 분석 표현 | 7/16 | 5 | 3/12 | 2 |
| 세 경로 합산 | 16/16 | 17 | 12/12 | 5 |

기준의 성분 레코드는 표적에서 표제어를 출력하지 않았다. 처음
실험에서는 분절되지 않은 동품사 경로가 있어야 정방향 형태를
기록할 수 있어 `이르러`가 누락됐다. 분절 여부와 무관하게 직접
생성 가능한 표제어를 자체 경로에 붙이면 이 경로를 찾는다.
`걸어`, `물어`, `들어`에서는 규칙 어간 분절과 불규칙
정방향 경로가 공존한다.

어간 분절에서 얻은 품사는 원천 사전의 주장이다. 원문 표본
12건에서 성분 사전이 낸 `짚다/VA` 한 건과 `남다/VA` 두 건은
한국어기초사전 해당 표제어 레코드에서 지지되지 않았다. 문형 선택
근거로 쓰려면 해당 표제어와 품사를 독립적으로 확인해야 한다.
`가져`는 정방향 표제어와 원문 정렬 후보 둘 다에서 빠지고,
원천 `Inflect.csv`에 `가지/VV/*+어/EC/*`로 남아 있다.
원천 표현 비교는 외부 대조다. compact 자원에 저장된 경로의
표제어라고 간주하지 않았다. 원천은 압축 과정에서 빠진 실제 어간
정보를 일부 복원하지만 `물어`에 `무르다`도 보고했다.
이 비교는 모음 연결형에 한정되며 일반 활용 전체의 표제어
포함률이나 문형 조회 가능률을 재지 않았다.

## 실행 비용

Apple M1 Max, macOS 26.6.2, Rust 1.97.0에서 동일한 release
검증기로 NFC·NFD 관측 2,116개를
비교했다. fresh process warm-up 1회 뒤 각 빌드를 5회 교차 실행했다.
괄호 안은 최소와 최대다. 처리량은 검증기가 기록한 각 입력의
국소 분석 시간 합을 사용하며 진단 TSV 직렬화는 제외한다.

| 빌드 | 분석 건/s | p95 µs | 최고 RSS B |
| --- | ---: | ---: | ---: |
| 기준 | 41,512 [38,203, 42,675] | 41.166 [39.833, 46.000] | 42,516,480 [42,418,176, 42,582,016] |
| 후보 | 41,474 [40,795, 41,949] | 40.709 [40.125, 41.292] | 42,369,024 [42,287,104, 42,434,560] |

처리량 중앙값 −0.09%, p95 −1.11%다. 매 실행의 최대 국소 분석
시간의 중앙값은 772.208 µs에서 1,151.709 µs로 늘었다. 처음
모음 연결형을 조회할 때 정방향 형태 인덱스를 준비하는 비용이
포함된다. 투영 전체의 관계, 역할, 미확정 관계와 미확정 역할은
같고, 경로는 70,500개에서 70,560개로 늘었다.
기본 Node WASM 2,548,611 B는 기준의 파일과 바이트 단위로 같다.

~~~sh
cargo build --locked --release -p kfind-testkit --bin verify-local-structure
awk -F '\t' 'BEGIN {OFS="\t"; print "id","edges","alternative_edges","roles","text"}
    NR>1 {print $2,"","",$3":Connective",$5}' \
    tools/morph-compare/local-connective-lemmas.tsv > "$fixture"
target/release/verify-local-structure "$component" "$fixture" > "$observations"
python3 tools/morph-compare/compare-connective-lemmas.py \
    tools/morph-compare/local-connective-lemmas.tsv "$observations" \
    --component-inflections "$mecab_source/Inflect.csv"
/usr/bin/time -l target/release/verify-local-structure "$component" "$ud_fixture" --projected-inventory
~~~

표제어 평가와 UD 측정 입력의 SHA-256은 각각
`c0f7e0bfc1ff11dcf621862084a4b4ca81f152dc0508de0a0218cae17afee2f7`,
`ee6194bd85653bbed2c46482774419d87f2608a0f2f74a7503b90ad30375b81d`이다.
[UD 측정 입력 구성](2026-12-02-compound-case-paths.md) ·
[Kaist 원천](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/ko_kaist-ud-train.conllu)
