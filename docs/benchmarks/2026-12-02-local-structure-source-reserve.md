# Kaist 국소 구조 보존 분할

Korean-Kaist 2.18 train의 17문서에서 40문장을 골라 수작업으로 주석했다.
검증기가 지원하는 어절 역할 253개와 원문에 드러난 필수 관계
86개, 허용 관계 4개를 기록했다. 관형절 머리, 연결절과 주절의
논항, 인용절 주변의 어절 역할, 주격과 보격의 대조, 보조
용언과 복합 서술어를 포함한다. 어절 번호는 문장부호를 제외하고
원문 순서대로 세었다.

앞선 Kaist 국소 관계 51문장, Kaist train pilot 22문장, 의문절
조사 검색 평가 및 모음 연결형 원문 점검에 들어간 문서와 겹치지
않는다. 기존 고정 평가 71,941행과 NFC 원문이 같은 문장은 없다.
경쟁 분석에 사용하는 표제어 가족의 독립성은 해당 평가 분할에서
따로 확인한다. 이번 주석에서 보존한 자료는 국소 관계와 어절
역할이다. 생략 논항, 절 범위 전체와 공유 구조를 포함한 별도의
정답 자료는 추가 주석이 필요하다.

원문 ID, 문서 ID, 원문 일치, 역할의 어절 번호와 관계의 양끝을
고정 원천과 대조했다. 40문장 모두 NFC 64 스칼라와 NFD 256 B
이하인 것을 확인했다. 제품 분석 출력은 주석에 사용하지 않았고,
분할 고정 뒤 별도 평가에서 후보와 기준선을 비교한다.

원천 SHA-256은
`6f99de7e21b8119022831afda52643dd8ff60ea386f2679c938dd7f652725d94`,
주석 SHA-256은
`30671f097472902582288ba6d2b18995f12cf3ee32ef634f06bc10d979de732b`이다.
[Kaist 원천](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/ko_kaist-ud-train.conllu) ·
[CC BY-SA 4.0](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/LICENSE.txt) ·
[주석 TSV](../../tools/morph-compare/local-structure-kaist-source-reserve.tsv)

## 두 번째 보존 분할

같은 고정 원천의 다른 17문서에서 43문장의 어절 역할 271개,
필수 관계 103개와 허용 관계 2개를 수작업으로 주석했다.
명사화된 인용 문장, 관형절 안의 논항과 밖의 명사구, 연결절의
공유 관계, 보조 용언을 포함한다. 첫 보존 분할과 앞선 Kaist
평가 분할에서 사용한 문서가 없고, 고정 71,941행과 NFC 원문이
겹치지 않는다. NFC·NFD 한도와 어절 번호를 원천에서 확인했다.
판정 결과를 조회하기 전에 주석과 표적을 고정했다.

두 보존 분할은 총 34문서, 83문장, 어절 역할 524개,
필수 관계 189개와 허용 관계 6개다. 두 번째 주석 SHA-256은
`32e5a96702aa93af07fdeb3947cb4eaf819e15bea36cdd43bd326160be598613`이다.
[두 번째 주석 TSV](../../tools/morph-compare/local-structure-kaist-source-reserve-2.tsv)
