# 국립국어원 유래 데이터 고지

원자료 저작자·제공자는 국립국어원입니다. kfind는 국립국어원이 제공하는
한국어기초사전, 표준국어대사전과 우리말샘의 고정 snapshot에서 다음 데이터를
추출·정규화·선별합니다.

- `data/enriched/predicates.tsv`와 `REPORT.tsv`
- `data/rules/nikl-modern-endings.tsv`
- `data/rules/nikl-modern-particles.tsv`
- `data/rules/nikl-attached-nominal-suffixes.tsv`
- `data/rules/stdict-nominal-prefix-components.csv`와 component 리소스의 해당 분석
- `data/rules/stdict-nominal-suffix-components.tsv`와 component 리소스의 해당 분석
- `data/rules/krdict-unsegmented-loanword-heads.rs`의 단일 차용 명사
- `data/rules/nikl-lexical-temporal-nouns.rs`의 기간 명사
- `data/rules/stdict-initial-noun-compound-origins.rs`의 합성어 첫 성분 기원
- `data/rules/nikl-doeda-hosts.rs`의 파생 용언 앞 성분
- `data/rules/nikl-prefix-ha-derivation-hosts.rs`의 접두 파생 명사와 `-하다` 결합
- `data/lexicon/predicates.tsv`의 `앞다투다` 동사 항목 (한국어기초사전 66877)
- `tools/nikl-lexicon/predicate_frames.py export`로 별도 생성하는 한국어기초사전 문형
- `data/rules/syntax-variant-endings.rs`의 우리말샘 옛말 어미와 해당 원천 ID

가공 과정은 필요한 표제어·품사·활용형·관련 형태와 source ID의 추출, Unicode
정규화, 동형이의 identity 보존, 중복 제거, 현대어·문법 범주 분류와 여러 사전의
근거 대조를 포함합니다. 사전 용례, 정의, 멀티미디어와 발음 자료는 재배포하지
않습니다. 고정한 snapshot 파일명, checksum, 추출 명령과 artifact checksum은
`data/SOURCES.toml`, enriched record 통계는 `MANIFEST.toml`과 `STATS.toml`에
기록합니다.

별도로 생성하는 문형 자료에는 뜻풀이와 문형의 원천 식별자, 문형 원문과
주석, 용법 참고가 포함됩니다.

위 데이터와 이를 변환하거나 내장한 native binary, WebAssembly, npm·Homebrew
package와 site 배포물의 해당 부분은 저작자표시-동일조건변경허락 2.0 대한민국
라이선스(CC BY-SA 2.0 KR)로 배포합니다. 독립적으로 작성한 kfind source code에는
이 데이터 라이선스가 아니라 저장소의 MIT License를 적용합니다.

- [한국어기초사전 저작권 정책](https://krdict.korean.go.kr/kor/kboardPolicy/copyRightTermsInfo)
- [표준국어대사전 저작권 정책](https://stdict.korean.go.kr/join/copyrightPolicy.do)
- [우리말샘 저작권 정책](https://opendict.korean.go.kr/service/copyrightPolicy)
- [CC BY-SA 2.0 KR](https://creativecommons.org/licenses/by-sa/2.0/kr/)

국립국어원은 kfind를 보증하거나 후원하지 않습니다.

## 합성 명사 검증 출처

Component 리소스의 `홈쇼핑` 명사 분절은 표준국어대사전의
`홈 쇼핑`(374325), `홈`(379267), `쇼핑`(194204) 표제어에서 확인했습니다.

`군복무`의 명사 성분은 우리말샘 `군 복무`(840051)와
표준국어대사전 `군`(40063), `복무`(437299)에서 확인했습니다.

`군일`의 접두사 분절은 표준국어대사전 `군-`(40278)와
`군일`(400185)의 표기와 뜻에서 확인했습니다.

굳어진 관형형 `군`은 국립국어원 온라인가나다 321212와 상담 사례 8012,
접두사 `군-`의 결합은 온라인가나다 311672와 《새국어생활》 2001년
여름호 139쪽에서 확인했습니다. 접두사 `정-`의 결합은 한국어기초사전
601975의 분절을 사용합니다.

`대부분`의 접두사 품사는 국립국어원 어휘의미 말뭉치 연구 분석 사업에서,
`대프랑스`의 결합은 표준국어대사전 412086과 79514에서 확인했습니다.
`원-`의 결합은 한국어기초사전 72699를 사용합니다.

`당분`, `영양분`, `자양분`, `철분`, `철분제`의 접미사 분절은 한국어기초사전의
`-분`(70379), `철`(24954), 표준국어대사전 `철분제`(490685)와
온용어 `철분제`(2487159)를 참고했습니다.

Component 리소스의 `일왕` 분절은 UD Korean-PUD 기여자들의
`w01095092`, `w01095093` 주석을 대조해 작성했습니다.
[Korean-PUD 원문](https://github.com/UniversalDependencies/UD_Korean-PUD/blob/e942f9c5e9351f37bcb8f202bb9df70f78c60d35/ko_pud-ud-test.conllu) · [원자료 CC BY-SA 3.0](https://github.com/UniversalDependencies/UD_Korean-PUD/blob/r2.18/LICENSE.txt)
