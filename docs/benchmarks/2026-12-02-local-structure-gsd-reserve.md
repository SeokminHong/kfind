# GSD 국소 관계 보존 분할

Korean-GSD 2.18 train의 표준어 원문 107문장을 검토했다. 어절
역할 675개와 국소 분석기가 표현하는 필수 관계 211개를 기록했다.
관형절과 주절, 조사 연쇄, 무표지 명사구, 연결절, 명사화, 복합
서술어를 포함한다. 이 분할의 관계 정답은 관측한 형태로 표시된
국소 관계를 다룬다. 절 전체의 범위나 드러나지 않은 논항은 별도
평가가 필요하다.

원천 4,400문장에서 NFC 64 스칼라와 NFD 256 B 이내인 원문을
골랐다. 문장부호를 제외한 어절 번호와 각 관계의 양끝을 확인했다.
선행 Kaist·PUD 분할과 고정 평가 71,941행에서 NFC 원문이 같은
문장은 0건이다. GSD train에 문서 ID가 없어 원출처 문서 단위의
중복 여부는 확인할 수 없다. 기존 Kaist의 문서 분리 결과는
별도 표본으로 집계한다. 어휘 가족 분리는 동형 판별 자료에 적용한다.
제품 출력 조회 전에 주석을 고정했다.

- 원천 SHA-256 `0bd96ceae934d1089ece599b8904b43b0074df75e41a8e07e4b72264337b39f8`.
- 주석 SHA-256 `b0f0c6d4c47d511f1d31d748ec9f1159b8d8758ed54445b15469a3cf0ccc71b2`.

[GSD 원천](https://github.com/UniversalDependencies/UD_Korean-GSD/blob/r2.18/ko_gsd-ud-train.conllu) ·
[CC BY-SA 4.0](https://github.com/UniversalDependencies/UD_Korean-GSD/blob/r2.18/LICENSE.txt) ·
[주석 TSV](../../tools/morph-compare/local-structure-gsd-source-reserve.tsv)
