# 열거 인용형 검색의 원문 범위

기준선은 `db4b40d3233b74ca80a36d36bd18e923f199b244`, 후보는
`ede48d5f9d6b60fd6db3b0e0a4030d3cede8bfbf`다. 열거의 `-ㄴ다거나/-는다거나/-다거나`를
현재 평서형, 과거 및 추측의 어미 경로에서 소비한다. 기존 어형 검증으로 받침과 불규칙,
높임의 결합 조건을 적용한다. 기본형을 종결한 동작 용언과 뒤에 글자가 붙어 연결형이
완성되지 않은 토큰은 새 경로를 열지 않는다.
[국립국어원 동사 -ㄴ다거나](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=86055) ·
[동사 -는다거나](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=86053) ·
[형용사·선어말어미 뒤 -다거나](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=86056)

## 자연 원문

Python 한국어 문서(523개 PO), Rust By Example 한국어판의 `src` Markdown,
Pro Git 한국어판의 `book` AsciiDoc과 MDN 한국어 JavaScript 가이드 전체에서
`rg -n -o '[가-힣]+다거나'`로 탐색했다. 대상 10곳을 모두 읽었다. Python 2곳과
Pro Git 3곳은 표준 형태이고 Pro Git 1곳은 `해야한다거나`로 붙여 쓴 원문이다.
Rust By Example의 `87323626c674fbad70e73c850b762d97726d075b`에서는 대상이 없었다.
MDN 24개 파일의 4곳은 구현 커밋을
고정한 뒤 검색 결과를 열기 전에 표제어와 범위를 판정했다. 이 네 곳은 후속 변경에
사용할 때 회귀 자료로 취급한다. 표본은 기술 번역문과 해당 어미에 국한된다.

| 원문 revision과 위치                                                                                                                                                                   | 질의       | UTF-8 core / token |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- | ------------------ |
| [Python 3.14 threading 414행](https://github.com/python/python-docs-ko/blob/001aba8c466a3ee95fb61ce1935573c7129a0865/library/threading.po#L414)                                        | 하다       | 68–71 / 68–80      |
| [Python 3.14 logging 1342행](https://github.com/python/python-docs-ko/blob/001aba8c466a3ee95fb61ce1935573c7129a0865/library/logging.po#L1342)                                          | 세다       | 127–130 / 127–139  |
| [Pro Git maintaining 712행](https://github.com/progit/progit2-ko/blob/f50647da032bf210ef91802290d60d05da1a9416/book/05-distributed-git/sections/maintaining.asc#L712)                  | 하다       | 30–33 / 30–42      |
| [Pro Git maintaining 746행](https://github.com/progit/progit2-ko/blob/f50647da032bf210ef91802290d60d05da1a9416/book/05-distributed-git/sections/maintaining.asc#L746)                  | 지우다     | 122–128 / 122–137  |
| [Pro Git environment 307행](https://github.com/progit/progit2-ko/blob/f50647da032bf210ef91802290d60d05da1a9416/book/10-git-internals/sections/environment.asc#L307)                    | 실행시키다 | 56–68 / 56–77      |
| [Pro Git introduction 133행](https://github.com/progit/progit2-ko/blob/f50647da032bf210ef91802290d60d05da1a9416/book/introduction.asc#L133)                                            | 하다       | 46–49 / 46–58      |
| [MDN Promises 317행](https://github.com/mdn/translated-content/blob/5943c1e9259159edd8f787a918a46ce98246ff4e/files/ko/web/javascript/guide/using_promises/index.md#L317)               | 나다       | 32–35 / 32–44      |
| 같은 MDN 원문                                                                                                                                                                          | 생기다     | 66–72 / 66–81      |
| [MDN Data structures 109행](https://github.com/mdn/translated-content/blob/5943c1e9259159edd8f787a918a46ce98246ff4e/files/ko/web/javascript/guide/data_structures/index.md#L109)       | 하다       | 60–63 / 60–72      |
| [MDN Regular expressions 40행](https://github.com/mdn/translated-content/blob/5943c1e9259159edd8f787a918a46ce98246ff4e/files/ko/web/javascript/guide/regular_expressions/index.md#L40) | 찾다       | 24–27 / 24–39      |

다음 표는 표준 표적의 줄·core·token 완전 일치 기준이다. 명시 `v:`와 무품사 열의
결과가 같아 품사 설정마다 같은 수치다. Raw는 미리 정한 UTF-8 범위 그대로 채점한다.
Reviewed는 원문을 다시 읽어 변경된 반환을 판정했다. Contract-adjusted는 계약 보정
0건으로 Raw와 같다. 표적 집합은 양성만 포함해 음성 분모가 0이다. 표 밖에서 새로
반환한 범위의 판정은 전체 문서 차이에 기록했다. User Intent에서 짧은 반환의
영향을 확인한 붙여쓰기 1곳은 표준 표에 넣지 않았다.

| 원문 · 모드            | 기준 Raw 및 계약 TP/FP/TN/FN · P/R/F1 (%) | 후보 Raw 및 계약 TP/FP/TN/FN · P/R/F1 (%) |
| ---------------------- | ----------------------------------------- | ----------------------------------------- |
| Python·Pro Git · Smart | 2/0/0/3 · 100/40/57.14                    | 5/0/0/0 · 100/100/100                     |
| Python·Pro Git · Token | 0/0/0/5 · —/0/0                           | 5/0/0/0 · 100/100/100                     |
| MDN · Smart            | 1/0/0/3 · 100/25/40                       | 4/0/0/0 · 100/100/100                     |
| MDN · Token            | 0/0/0/4 · —/0/0                           | 4/0/0/0 · 100/100/100                     |

각 작업은 해당 파일 전체에서 `kfind --data-dir "$resources" --boundary "$mode" --json
"$query" "$file"`을 실행했다. 10개 파일·질의 조합을 두 품사 설정과 두 경계 모드에
적용했다. 40작업의 전체 반환은 1,037개에서 1,067개로 늘었다. 추가된 32개 중
30개는 표준 표적이며, 2개는 Pro Git 붙여쓰기에서 core가 같은 `한다`를 `한다거나`로
넓힌 결과다. 이 두 짧은 범위만 사라졌다. MDN 16작업은 136개에서 150개로 늘고,
달라진 원문 범위 14개를 모두 확인했다. 변경되지 않은 전체 범위의 의도와 모든
문서의 미발견 범위는 따로 전수 주석하지 않았다.

기준선의 Smart는 `센다거나`, `실행시킨다거나`, `찾는다거나`에서 사전 성분으로
어미를 끝까지 확인했다. Token에는 그 증명이 없었다. 세 문서의 `한다거나`와
`지운다거나`, `난다거나`, `생긴다거나`는 입력 앵커 이후의 어미 전이에서 누락됐다.
회귀에서는 `읽는다거나`, `좋다거나`, `걸었다거나`, `읽으시겠다거나`의 범위와
`가다거나`, `읽었다거나를`의 미반환을 확인했다. 기존 UD 5,035행은 양쪽 Full POS
Smart의 모든 반환 배열이 같았고, `verify-gold --reviewed-differences`와 형태·질의·
매처·검증 도구의 Rust 테스트가 통과했다.

## 실행 성능

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Node 26.11.1과
Python 3.14.8을 사용했다. 입력은 기준선의 `data/fixtures/ud_morphology_cases.tsv`
5,035행에서 열 순서대로 `id`, `query`, `pos`, `text`, `expected`(`no-match` 이외),
`gold_byte_start`, `gold_byte_end` 순의 JSON 객체를 만든 UTF-8 JSONL이다. 각 줄은
Node `JSON.stringify`로 직렬화하고 LF로 끝낸다. 입력 SHA-256은
`cc93f8adb2f9b640927bcb4d0fe01b9a23d76c5f720f6229c23064dbfd05008f`다.
양쪽 리소스는 같은 [Full POS 및 성분 자원](../../data/generated/README.md)의 고정
SHA-256을 확인했고, `data/enriched/predicates.tsv`의 SHA-256은
`c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03`다.

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
scripts/benchmark-run.sh run --name enumerative-quotative -- \
  python3 tools/morph-compare/measure-smart.py "$fixture" "$output" \
  --baseline "$baseline_runner" db4b40d3 "$full_pos" "$component" "$predicates" \
  --candidate "$candidate_runner" ede48d5f "$full_pos" "$component" "$predicates"
```

새 프로세스로 예열 1회 후 순서를 교대해 5회 실측했다. 값은 중앙값 [최소, 최대]다.
실행별 p95는 최근접 순위이며 RSS는 macOS `/usr/bin/time -l`에서 읽었다.

| 실행   | 초기화 ms               | 건/s                          | p95 ms                  | 최고 RSS KiB            |
| ------ | ----------------------- | ----------------------------- | ----------------------- | ----------------------- |
| 기준선 | 65.279 [64.967, 65.791] | 18,706.5 [18,526.7, 19,019.0] | 0.1358 [0.1351, 0.1386] | 74,432 [74,080, 74,480] |
| 후보   | 64.649 [64.153, 65.351] | 18,732.5 [18,540.7, 18,818.5] | 0.1368 [0.1358, 0.1384] | 74,416 [74,288, 74,496] |

처리량은 +0.14%, p95는 +0.74%이며 반복 측정 범위가 겹친다. 전체 반환 배열의
SHA-256은 양쪽 `eaa08133c57a97e6d2cbaac48dd76ef07c2f3039d2ec805c69cc9b739cd06c26`이다.
이 측정은 작은 문서에서 질의를 바꾸는 형태 검증 비용을 다룬다. 대용량 문서와
브라우저 실행 성능은 이 표의 범위 밖이다.
