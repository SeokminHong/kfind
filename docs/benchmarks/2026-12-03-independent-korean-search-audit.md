# 독립 한국어 검색 종합 평가

2026-12-03. 시작 revision `f2f9c28d18848c4f128ae07ee1a42e2c3a028fe4`,
종료 측정 revision `307ee18c7a7acbff85bcccb496a4c1c5c98b3061`.

## 최종 미사용 원문

[김소월의 진달래꽃, 현대어 전사](https://ko.wikisource.org/w/index.php?oldid=430575),
[개인정보 보호법 제3조](https://www.law.go.kr/LSW/lsLawLinkInfo.do?chrClsCd=010202&lsJoLnkSeq=900072509),
[국립중앙박물관의 청자 향로 해설](https://www.museum.go.kr/MUSEUM/contents/M0501000000.do?relicRecommendId=16860&schM=view)의
전체 행과 본문 문단을 사용했다. 총 36행·문단, 8,015바이트다. 두 revision의 결과를 보기 전에
13개 문서·질의 쌍과 정답 56개 범위를 지정했다. 대상에 문학의 `가시옵소서`·`흘리오리다`,
법령의 `처리하여야`·`보장되도록`, 박물관 해설의 `피웠는지`·`떠받치고`를 포함했다.

배포 및 개발 리소스로 각각 실행했다. 명시 품사와 무품사 Smart, 명시 품사 Exploratory의
원문 범위가 시작과 종료 revision에서 모두 같았다. 이 표본에서 표준 검색의 정답 누락과
Exploratory의 추가 반환은 모두 0건이다.

| 평가 | TP / FP / TN / FN | 정밀도 / 재현율 / F1 (%) |
| --- | ---: | ---: |
| Raw | 56 / 8 / 3 / 0 | 87.50 / 100 / 93.33 |
| Reviewed | 56 / 8 / 3 / 0 | 87.50 / 100 / 93.33 |
| Contract-adjusted | 64 / 0 / 3 / 0 | 100 / 100 / 100 |
| User Intent 3쌍 | 33 / 0 / 0 / 0 | 100 / 100 / 100 |

8건 모두 `개인정보처리자`의 명사 성분 `개인정보`다. Raw와 Reviewed의 독립 체언 범위에는
넣지 않았다. 계약 보정에서는 `개인정보` 명사와 `처리`·`-자`의 파생 체언이 이루는 합성의
확인된 성분을 포함했다. 사용자 의도는 시에서 떠나는 행위를 찾고, 법령에서 보호 대상과
책임 주체의 언급을 함께 찾으며, 해설에서는 향을 피우는 행위를 찾는 경우다. TN은 정답이
없는 문서·질의 쌍에서 센다. 이 표본을 코드 변경에 사용하지 않았다.

## 개발군과 회귀 검증

다음 수치는 각 보고서의 비교 revision에서 같은 조건으로 측정했다. 분모에는 서로 다른
문서, 문장과 오류 유형이 들어가므로 표의 수치를 합산하지 않는다.

| 교정 범위 | 원문 결과 |
| --- | --- |
| 인용 양보형 | 문학·백과·법령 원문 정확 범위 66/67→67/67. [평가](2026-12-03-report-concessive-document-audit.md) |
| 형용사 관형형 경쟁 | Kaist·KSL 확인 대상 249문장에서 동사 관형형 두 건을 유지하고 내부 오탐 171건을 제거했다. [평가](2026-12-03-adjectival-adnominal-competition.md) |
| 호격·여격 축약 | 문학·박물관·기술 원문 16쌍의 Raw 정확 범위 109/111→111/111, FP 14→12. [평가](2026-12-03-vocative-dative-document-audit.md) |
| 보조 용언 경쟁 | Kaist·KSL 5,896쌍에서 변경 범위를 확인해 명시 품사 오탐 9개와 Smart 오탐 16개를 제거했다. [평가](2026-12-03-attached-auxiliary-host-competition.md) |
| 반복 조사 | React 한국어 문서의 자연 교정 12건 중 정확 범위 5→6건. [평가](2026-12-03-repeated-particle-recovery.md) |
| 지역 종결형 | 지역형 원문 6건을 정확한 범위로 새로 반환했다. [평가](2026-12-03-regional-polite-ending.md) |
| 두벌식 | 단일 키 통제 932/2,890→1,645/2,890, Pro Git 자연 교정 6/7→7/7. 연속 키 통제 32/133→38/133, Rust 한국어 책 자연 교정 4/11→5/11. [단일 키](2026-12-03-dubeolsik-key-recovery.md) · [연속 키](2026-12-03-repeated-ending-key-recovery.md) |
| 검색 완료 상태 | Rust·CLI·WASM이 미지원이나 한도를 반환하며, 이미 확인한 일치 범위를 보존한다. [실행 경로와 비용](2026-12-03-recovery-completion-status.md) |

고정 UD 5,035개의 명시 품사 반환 배열은 같은 리소스끼리 비교하면 모두 동일했다. Smart는
배포와 개발 리소스에서 각각 `이야기했다` 내부의 대명사 `이` 오탐 한 개가 사라졌다. 종료
revision의 두 리소스끼리 비교하면 반환 범위가 명시 품사에서 200쌍, Smart에서 175쌍
달랐다. 리소스 간 차이는 품질의 증감과 구분한다. 호격·여격 조사 감사의 표준 원문에서
Exploratory가 더한 범위 27개는 모두 오탐이었다. 이 가운데 일부처럼 원문과 복구 결과가
동시에 온전한 후보인 입력은 문장 구조와 어휘 결합 근거가 필요하다. 복수 키 누락이나 표적
주변의 오타가 문맥 근거를 지우는 경우에도 추가 평가가 필요하다.

## 리소스와 실행 비용

배포 v1.1.0과 개발 빌드의 Full POS 및 성분 리소스 SHA-256은 다음과 같다. 두 실행의 확장
사전은 `c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03`이다.

| 리소스 | Full POS SHA-256 | 성분 SHA-256 |
| --- | --- | --- |
| 배포 | `012a2ecfc9ee049cb48f655eb240fa2ed6fc739dfde01526078a976549246e88` | `eb59a212200441a7b37554d334541332b6dfc386a77a513c0f63c9660ba9ec42` |
| 개발 | `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0` | `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01` |

고정 UD와 배포 자원으로 예열 1회 뒤 실행 순서를 교대로 각각 5회 측정했다.
Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Python 3.14.8.
표는 중앙값 [최소, 최대]다.

| 실행 | 초기화 ms | 처리량 건/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 시작 | 66.400 [63.139, 77.065] | 18,712.4 [14,744.9, 19,413.3] | 0.1380 [0.1327, 0.1461] | 74,160 [73,952, 74,352] |
| 종료 | 65.167 [61.837, 76.881] | 18,738.4 [11,709.5, 19,638.7] | 0.1362 [0.1315, 0.1495] | 74,400 [74,080, 74,640] |

처리량 중앙값 +0.14%, p95 −1.30%이며 반복 범위가 겹친다. 첫 결과와 메모리의 기존
실행 경로별 측정, 외부 분석기의 원문 직접 검색을 포함한 같은 평가군 비교는 각각
[소비 경로별 실행 비용](2026-12-03-performance-20-final.md)과
[검색 워크로드 비교](2026-12-02-search-workflows.md)에 보존했다. 해당 수치는 보고서에
기록된 revision의 결과다.

## 재실행

세 소스 HTML을 각각 `poem.html`, `privacy.html`, `museum.html`로 저장한다. 생성기는
본문 SHA-256을 확인한다. Raw·Reviewed JSONL은
`35cf9b3f72a339316ab330bb80caacc1782a605a112d4741a928255aa822ea11`, 계약 보정은
`985aaaf27d29ff497b0fe9403c7d377b9ccc71830d3cc5e4e134f91c40a902a0`, 사용자 의도는
`fd5e493e1f1aa7f5a1ae983811a1d2d87d0d1fe7b4a20091843c1bbe20b541c5`이다. UD 입력은
`cc93f8adb2f9b640927bcb4d0fe01b9a23d76c5f720f6229c23064dbfd05008f`이다.

```sh
python3 tools/morph-compare/real_corpus/final_natural_reserve.py "$sources" --scoring raw > "$raw"
python3 tools/morph-compare/real_corpus/final_natural_reserve.py "$sources" --scoring contract-adjusted > "$adjusted"
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
"$runner" boundary full-pos smart "$raw" "$explicit"
"$runner" untagged full-pos smart "$raw" "$smart"
"$runner" robustness full-pos exploratory "$raw" "$exploratory"
python3 tools/morph-compare/real_corpus/score_document_spans.py "$raw" "$explicit" "$smart" "$exploratory"
python3 tools/morph-compare/real_corpus/score_document_spans.py "$adjusted" "$explicit" "$smart" "$exploratory"
scripts/benchmark-run.sh run --name independent-korean-search -- \
  python3 tools/morph-compare/measure-smart.py "$ud" "$timing" \
  --baseline "$baseline_runner" f2f9c28d "$full_pos" "$component" "$predicates" \
  --candidate "$candidate_runner" 307ee18c "$full_pos" "$component" "$predicates"
```
