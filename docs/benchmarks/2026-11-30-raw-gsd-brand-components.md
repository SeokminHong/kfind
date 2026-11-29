# 원문 GSD의 고유명사와 차용 성분

원문 18행에서 전체 명칭과 일치한 부분의 관계를 확인했다.
16행에서 명사 성분을 확인했다. `소녀시대`의 `소녀`,
`무한도전`의 `무한`, `뉴욕뉴욕`의 두 `뉴욕`은 이름을
이루는 명사다. `자음수`, `자음유액`, `자음생크림`의
`자음`은 음을 보하는 전통 용어에서 왔다. `설화수`의
`설화`는 이전 브랜드 이름과 연결된다. `스마트 미터`,
`소셜 미디어`와 같이 별도로 표기한 용례도 대조했다.
[국립민속박물관 소녀시대](https://folkency.nfm.go.kr/en/topic/detail/12035) ·
[MBC 무한도전](https://www.imbc.com/broad/tv/ent/challenge/info/index.html) ·
[한국어기초사전 무한](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=55190) ·
[국립국어원 온용어 자음](https://kli.korean.go.kr/term/trgtWord/indexTrgtWord.do?trgtWordNo=223345977) ·
[설화수 브랜드 연혁](https://www.sulwhasoo.com/kr/ko/resource/attach/sulwhasoo_sustainability_report_kr_0403.pdf) ·
[국립국어원 온용어 스마트 미터](https://kli.korean.go.kr/term/trgtWord/indexTrgtWord.do?trgtWordNo=155763)

`와이어스`는 원어 `Wyeth` 전체가 하나의 이름이다.
`탐앤탐스`의 `탐앤`은 이름과 연결어에 걸친 범위다.
두 반환을 명사 질의의 제품 오탐으로 기록했다.
[화이자와 한국화이자의 역사](https://kobia.kr/member_company/data/100/a3b9fe725e.pdf) ·
[탐앤탐스 브랜드](https://www.tomntoms.com/brand)

같은 출력으로 고정 71,941행을 재채점했다. 원문 범위 검토
대기는 51행 56범위에서 33행 33범위로 줄었다. 고정 음성과
교정 GSD의 범위 검토 대기 및 세 입력의 제외 범위 검토 대기는
0이다. 행렬은 TP, FP, TN, FN 순서이며 지표는 precision,
recall, F1의 백분율이다.

| 입력 | 원본 행렬 및 지표 | 계약 행렬 및 지표 | FPc / FNc |
| --- | --- | --- | ---: |
| 고정 음성 양쪽 | 0, 2,995, 50,313, 0 / 0, 0, 0 | 1,430, 1,455, 50,273, 0 / 49.57, 100, 66.28 | 1,457 / 0 |
| 원문 GSD 검토 전 | 8,223, 0, 0, 1,112 / 100, 88.09, 93.67 | 8,967, 24, 142, 131 / 99.73, 98.56, 99.14 | 36 / 131 |
| 원문 GSD 검토 후 | 8,223, 0, 0, 1,112 / 100, 88.09, 93.67 | 8,982, 26, 142, 114 / 99.71, 98.75, 99.23 | 38 / 114 |
| 교정 GSD 양쪽 | 9,283, 0, 0, 15 / 100, 99.84, 99.92 | 9,280, 4, 14, 0 / 99.96, 100, 99.98 | 10 / 0 |
