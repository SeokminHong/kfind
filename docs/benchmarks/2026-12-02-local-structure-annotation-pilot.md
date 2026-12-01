# 국소 구조 수작업 주석 표본

| 원천 | 문서 | 문장 | 어절 역할 | 필수 관계 | 허용 대안 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Korean-Kaist 2.18 train | 18 | 22 | 109 | 44 | 2 |
| Korean-PUD 2.18 test | 18 | 18 | 86 | 24 | 0 |

원문에서 현재 국소 구조 검증기의 관계와 어절 역할을 직접
주석했다. 관계는 실제 귀속의 양끝 어절을 사용한다. 생략된
논항은 별도 어절로 만들지 않았다. `두루마리를 펴서 썼다`는
두 번째 용언에 목적어가 연결되는 읽기도 허용한다. 보격 조사
`이`는 주격 관계 집계에서 제외했다. 원문과 역할 위치를 먼저
고정했고 분석기 출력은 주석에 사용하지 않았다.
[Kaist 주석](../../tools/morph-compare/local-structure-kaist-train-pilot.tsv) ·
[PUD 주석](../../tools/morph-compare/local-structure-pud-pilot.tsv)

Kaist는 문서별 최대 두 문장을 골랐다. 기존 국소 구조 51문장이
사용한 문서나 개발 중 논항 대조에 쓴 문서는 포함하지 않았다.
고정 평가 71,941행, 감사 762행, 복원 Query matrix 2,592행,
이전 무품사 1,000행 및 Robust 500행과 NFC 원문이 겹친 문장은
0개다. 어휘 가족은 최종 독립 경쟁 분석 분할을 정할 때 별도로
대조해야 한다. 이 표본으로 그 분할의 크기를 집계하지 않는다.

PUD는 기존 고정 음성에 문장 ID와 NFC 원문이 같은 17문장이
있고 문서 단위로는 18개가 겹친다. 국소 역할과 관계는 새 주석이며
원문 재사용을 확인하는 개발 대조로 사용한다.

Kaist 원천 SHA-256은
`6f99de7e21b8119022831afda52643dd8ff60ea386f2679c938dd7f652725d94`,
주석 TSV는
`19061eea4a27465c9be7676d432767caa9410e91d23d70b452e7a994dd46c456`이다.
PUD 원천 SHA-256은
`55f9c8d465400e070664c5319091d31ce35a16ec220b0bebc5e3c9b12f530948`,
주석 TSV는
`12294a2460ddd6d7a11c0f991ad73f1f05c67d0dd919ef6335fa7ce064136643`이다.
[Kaist 원천](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/ko_kaist-ud-train.conllu) ·
[Kaist CC BY-SA 4.0](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/LICENSE.txt) ·
[PUD 고정 원천](https://github.com/UniversalDependencies/UD_Korean-PUD/blob/e942f9c5e9351f37bcb8f202bb9df70f78c60d35/ko_pud-ud-test.conllu) ·
[PUD CC BY-SA 3.0](https://github.com/UniversalDependencies/UD_Korean-PUD/blob/r2.18/LICENSE.txt)
