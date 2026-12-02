# 새 GSD 원문의 관형절 범위

Korean-GSD 2.18 train의 원문 7문장에서 관형절 11곳의 서술어 끝,
머리 체언과 왼쪽 범위를 검토해 f2b0d9ca에서 고정했다.
여러 관형절, 구두점과 인용 표기, 괄호가 붙은 인명,
내부 명사구와 외부 연결절이 있는 문장을 포함한다.
`의외로 이 버튼을 모르는 사람들이 꽤 있다`에서는 `의외로`가 사람의
수에 대한 평가라는 해석에서 왼쪽 범위를 기록했다.
해당 구간 밖 관계에는 음성 정답을 부여하지 않았다.
[GSD 원천 및 라이선스](https://github.com/UniversalDependencies/UD_Korean-GSD/tree/r2.18)

| 방식 | 서술어 끝·머리 일치 / 11 | 왼쪽 범위까지 일치 / 11 | 머리 일치에서 시작 부족/초과 |
| --- | ---: | ---: | ---: |
| 직접 격 논항 | 10 | 3 | — |
| 격 논항의 명사구 확장 | 10 | 5 | 5/0 |
| 인접 부사 추가 | 10 | 4 | 5/1 |
| 부사격과 무표지 체언 추가 | 10 | 4 | 2/4 |
| 양립하는 형태 경로의 직접 귀속 | 10 | 3 | 7/0 |

기준 2e0bc9817e7fe3888c68b7741f24ca0171c0abd2와 유표 명사구 범위
후보 7dac1117d84b16e4850fec38a148d90ac67d8017의 위치 정확도는 같았다.
이 표는 좌표 일치를 채점한다. 전체 관계의 precision이나 동일 어절에
대한 모든 대안의 정확도는 이 주석에서 평가할 수 없다. Raw와 계약
보정은 같고 별도 검토는 0건이다.

괄호·따옴표가 포함된 어절을 공백 기준으로 자르면 분석기의
어절 번호와 개수가 달라진다. 기존 범위 평가기에서 그 차이 때문에
색인 오류가 발생했다. 평가기는 분석기와 같은 문자 범주로
어절을 세고 어절 사이의 실제 문장부호를 확인한다. 기존 관형절
32곳의 점수는 이전과 같았다.

```sh
suite=tools/morph-compare/competition
target/release/verify-local-structure "$component" \
  "$suite/relative-scope-reserve-source.tsv" --relative-constituents > "$observed"
python3 "$suite/relative_clause_spans.py" "$suite/relative-scope-reserve-spans.tsv" \
  "$suite/relative-scope-reserve-source.tsv" "$observed"
```

[기존 관형절 평가](2026-12-02-relative-constituent-projection.md)
