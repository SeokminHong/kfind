# 원문 GSD의 남은 명사 범위

원문 33행을 검토했다. 29행에 명사 범위를 기록했다.
`범핑수요`의 `범핑`은 반도체 공정 이름이고 `다운펌`과
`미니홈피`에는 각각 시술 유형과 규모를 나타내는 앞 성분이
있다. 국회 상임위원회의 `문화`, 증권사 이름의 `동양`,
도로 이름의 `춘천`은 기관 자료의 명칭과 대조했다.
[네패스 범핑 공정](https://www.nepes.co.kr/kr/business/semiconductor/wlp.php) ·
[다운 펌 특허](https://patentimages.storage.googleapis.com/pdfs/8a565995e8c657eaf7fc/1020130046167.pdf) ·
[한국어기초사전 미니](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=15758) ·
[국회법 개정문](https://www.law.go.kr/lsInfoP.do?chrClsCd=010202&lsId=001416&lsiSeq=137348&urlMode=lsEfInfoR&viewCls=lsRvsDocInfoR) ·
[유안타증권 사업보고서](https://www.yuantakorea.com/images/ir/acrdown/fy2016_report.pdf) ·
[서울춘천고속도로 운영사](https://www.hdc-holdings.com/ko/business/energy/schighway)

`지배기간`, `오천원을`, `사고발생시`, `창단때부터`,
`170만건`은 등록 교정에서 복원한 공백을 확인했다.
해당 어절만 제외하고 동일 문장의 독립 명사나 사전에 등재된
합성 명사 성분을 보존했다.
[국립국어원 단위 명사 띄어쓰기](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=27&pageIndex=1&qna_seq=336528) ·
[한국어기초사전 건수](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=23712)

`탈주자주의자`의 앞부분은 주자주의를 벗어난다는 구조이며,
`사무전`은 사신 무기장인 전문학교의 준 이름이다.
`매치박스`와 `조인스랜드`는 원어 명칭의 성분 경계를
대조했다. 독립 명사 범위를 벗어난 네 반환을 오탐에 포함했다.
[소울이터 16권 소개](https://m.yes24.com/Goods/Detail/4743271) ·
[Matchbox Twenty 공식 사이트](https://matchboxtwenty.com/news/how-it-started-how-its-going-matchbox-twenty-ep/)

같은 출력으로 고정 71,941행을 재채점했다. 원문 GSD에서
추가 반환의 검토 대기 33행 33범위를 해소했다. 세 입력의
양성 및 제외 범위 검토 대기는 0이다. 원문 누락 86행은
현재 등록된 기대 범위로 집계했다. 행렬은 TP, FP, TN, FN
순서이며 지표는
precision, recall, F1의 백분율이다.

| 입력 | 원본 행렬 및 지표 | 계약 행렬 및 지표 | FPc / FNc |
| --- | --- | --- | ---: |
| 고정 음성 양쪽 | 0, 2,995, 50,313, 0 / 0, 0, 0 | 1,430, 1,455, 50,273, 0 / 49.57, 100, 66.28 | 1,457 / 0 |
| 원문 GSD 검토 전 | 8,223, 0, 0, 1,112 / 100, 88.09, 93.67 | 8,982, 26, 142, 114 / 99.71, 98.75, 99.23 | 38 / 114 |
| 원문 GSD 검토 후 | 8,223, 0, 0, 1,112 / 100, 88.09, 93.67 | 9,006, 30, 142, 86 / 99.67, 99.05, 99.36 | 42 / 86 |
| 교정 GSD 양쪽 | 9,283, 0, 0, 15 / 100, 99.84, 99.92 | 9,280, 4, 14, 0 / 99.96, 100, 99.98 | 10 / 0 |
