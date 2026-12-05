# P2 인코딩과 matcher 통합 후보의 M1 관측

기준은 `f91768577746a3327e326e618c4391452d962fe8`입니다. 인코딩 단독 후보는
`fb8a092ee9dea1299b599520681d639328a71a9a`입니다. 인코딩 메타데이터를 포함한
`b69fd1cb797123c86696745a9ed55569fc7ebda3`에 matcher 변경 `57fea1e8`을
적용한 통합 관측의 제품 커밋은 `e7a7db3f2d1bd84f5ebe628f7a3a357de9a6d736`,
트리는 `22af1991f3afd5cbd8655de100471b4a7dc718fb`입니다. 환경과 리소스는
[M1 기준선](2026-12-05-p2-m1-baseline.md)과 같습니다.

## UTF-8 일반 검색

1 MiB 위키 원문의 Smart·Literal 16조건을 기준과 교대 실행했습니다. 인코딩 단독 후보는
전체 JSON과 종료 상태가 기준과 일치했습니다. 통합 후보의 JSON은 모든 반환 레코드에서
`input_encoding: "utf-8"`을 확인한 뒤 해당 필드를 제외한 전체 검색 결과가 일치했습니다.
[인코딩 단독 원시 관측](assets/2026-12-05-p2-m1/encoding-candidate-cli.jsonl)

| 질의와 범위 | 기준 (ms) | 통합 후보 (ms) |
| --- | ---: | ---: |
| 평문 Raw, `n:한국 v:되다` | 73.38 | 74.43 |
| 평문 Auto, `n:한국 v:되다` | 117.39 | 116.25 |
| Markdown Auto, `n:한국 v:되다` | 117.83 | 113.90 |
| 평문 Raw Literal, `한국` | 11.39 | 12.79 |
| 평문 Auto Literal, `한국` | 11.46 | 12.74 |

## 256 MiB 여러 줄 Raw Literal

동일한 ASCII stdin fixture의 `left\nright` 질의를 예열 1회 뒤 5회 교대 측정했습니다.
모든 실행이 256을 반환했고 출력 해시와 종료 코드 0이 일치했습니다.

| 인코딩과 후보 | 기준 중앙값 (ms) | 후보 중앙값 (ms) | 후보 최대 RSS 중앙값 (MiB) |
| --- | ---: | ---: | ---: |
| Auto, 인코딩 단독 | 48.98 | 182.55 | 8.52 |
| Auto, 통합 | 49.12 | 173.50 | 8.53 |
| 명시적 UTF-8, 통합 | 81.87 | 87.80 | 8.59 |
| Auto, 입력 복사 개선 후보 `3c9d92c7` | 49.53 | 62.28 | 8.61 |

Auto 인코딩 회귀는 메타데이터와 matcher 변경 전의 인코딩 단독 후보에서도 발생했습니다.
명시적 UTF-8은 인코딩 감지 구간을 거치지 않으므로, 이번 입력에서는 ASCII 감지 준비 비용을
분리하는 대조군입니다.
[Auto 단독](assets/2026-12-05-p2-m1/encoding-literal256.jsonl) ·
[Auto 통합](assets/2026-12-05-p2-m1/combined-literal256.jsonl) ·
[명시적 UTF-8](assets/2026-12-05-p2-m1/combined-literal256-explicit.jsonl) ·
[입력 복사 개선](assets/2026-12-05-p2-m1/fast-encoding-literal256.jsonl)

## 256 MiB 희소 단일 행의 Auto 진행

`plain-line-output-audit.mjs`의 기존 256 MiB 입력에서 Raw 전체 텍스트 출력은 기준과
일치했습니다. 통합 후보의 Auto는 원문 오프셋 134,216,977에서 진행점이 없는 입력으로
처리해 종료 코드 2와 출력 0바이트를 반환했습니다. 새 입력 청크 경계에서 Auto가
문장 끝에서 진행한 뒤 표현 진행점을 보존합니다. 다음 진행 창 안에 문장 끝이 없는
평문이 이어지면 이 경로는 `Keep`을 반환하고, 창이 가득 차면 입력 오류로 끝납니다.
입력 읽기는 이미 남은 창 용량을 준수합니다.
입력 복사를 줄인 `3c9d92c7`에서도 같은 오프셋, 종료 코드와 출력 크기로 재현했습니다.
제품 수정 `cd9075a7`은 확정된 문장 뒤 평문을 원문 후보 진행점까지 검색합니다.
128 KiB 디코딩 창으로 검증한 테스트는 수정 전 원문 오프셋 9,480에서 입력 오류로
끝났으며 수정 후에는 앞쪽 강조 구간과 뒤쪽 평문의 일치 2건을 순서대로 반환했습니다.

Auto·Text의 4 MiB Fuzzy+Precise 상세 JSON은 입력 인코딩 필드 25바이트를 검증한
후 기준과 전체 해시 및 종료 상태가 일치했습니다. 유효 범위는 각각
689,580,999바이트와 459,617,862바이트였고, 통합 후보 RSS는 112.98·99.52 MiB였습니다.
16·64 MiB 긴 링크, 256 MiB Raw 페이저 및 1,000,001개 전체 열거도 통합 후보에서 확인했습니다.

### 평문 진행점 수정 실험

`3c9d92c7`과 matcher 변경을 결합한 격리 트리에서 진행점 뒤의 전체 입력 창이 같은
원문 표현임을 확인할 수 있을 때 Raw 진행점으로 처리했습니다. 이전 표현 범위의
처리 위치와 원문 오른쪽 검증 문맥을 보존했습니다. 256 MiB 텍스트의 268,435,456바이트
출력과 JSON Lines의 268,435,882바이트 검색 결과가 Raw·Auto 모두 기준과 일치했습니다.
JSON은 `input_encoding` 25바이트를 검증한 뒤 전체 나머지를 비교했습니다.
실험 바이너리 SHA-256은 `05a044be5f4c8149c7428df4ac2a8abef498240e9ab65d432436b7c995fa6e0c`입니다.
[재현 패치](assets/2026-12-05-p2-m1/auto-identity-continuation-probe.patch) ·
[원시 관측](assets/2026-12-05-p2-m1/auto-identity-continuation-probe.jsonl)

### 커밋을 적용한 빌드

`3c9d92c7`에 matcher 변경과 진행점 수정을 적용한
`af9c67493e9ab00390a213db327f4a41c75c3143`의 트리는
`d6a85dd365ff5798a5837f2081217913526697db`입니다. Native 실행 파일 SHA-256은
`9e7361c9617c4bde8ac1ddae232d25367b0db5c786b74c03a57c730f815076cb`입니다.
Raw·Auto 4개 조합의 종료 코드는 0이며 각 전체 텍스트와 JSON Lines 검색 결과가
기준과 일치했습니다. JSON의 입력 인코딩 필드 25바이트를 검증한 뒤 전체를 대조했습니다.
이 출력 검사는 전체 바이트와 레코드 순서를 대조하기 위해 각 조합을 1회 실행했습니다.
[텍스트 원시 관측](assets/2026-12-05-p2-m1/committed-text256.json) ·
[JSON Lines 원시 관측](assets/2026-12-05-p2-m1/committed-json256.json)

### 대형 자연 문서

저장소의 `site/public/playground/korean-wikipedia-20231101-ko-1mib.txt`와 기준 트리의
`specs/kfind.md`에서 CP949로 표현할 수 있는 완전한 줄을 원래 순서로 남겼습니다.
남은 줄을 UTF-8과 LF로 이어 16 MiB 안에 들어가는 마지막 완전한 줄까지 반복했습니다.
`--threads 1 --count -- 걷다`의 결과는 기준과 수정 후보에서 같았습니다.

| 원문 | 바이트 | 입력 SHA-256 | Raw 개수 | Auto 종료 코드 |
| --- | ---: | --- | ---: | ---: |
| 위키 | 16,776,456 | `0ccd1dd3cc5252b63cf6a04878c51edee73f76ad29d37b6d26f04cd10d6cb2b2` | 114 | 2 |
| 기술 사양 | 16,777,179 | `5975e058a8c1c957845f5aab141825717755182d3c9ed01b5c405e1e40f64447` | 3,414 | 2 |

두 Auto 입력 모두 원문 바이트 0부터 16,711,680바이트 안에 확정 경계를 찾지 못했습니다.
평문 문단과 목록의 줄바꿈을 구분하는 별도 계측에서는 앞쪽 일부 경계를 통과했지만,
위키의 다음 경계에서는 미해결 링크 참조가 확인됐습니다. 기술 사양은 끝까지 검색하지
못하고 `presentation-limit`을 보고했습니다. 이 계측 변경은 제품에 포함하지 않았습니다.

### 긴 줄과 앞뒤 문맥의 경로 정렬

기존 `2026-12-04-output-handoff/measure.mjs`의 `wide` 조건으로 예열 1회 뒤 5회
교대 측정했습니다. 각 작업자 수의 예열에서 21개 JSON 레코드의 입력 인코딩을 확인하고
나머지 234,885,623바이트의 순서와 내용을 기준과 대조했습니다. 측정 반복에서는 두
빌드의 각 원본 출력 해시를 한 번씩 계산해 예열에서 확인한 해시와 비교했습니다.
후보에는 Windows의 공통 레코드 소비 변경 `f7577d73`도 포함됐습니다.
제품 커밋은 `2f9b7f43c811f61529836d79172638bf062bd0cd`, 트리는
`1dfdb908bd5c8093107d4cb046b056593ebb457d`, Native SHA-256은
`60f38c9629bc49a0a7a579b099b22c2dc05b122ca0594dd0ff7b5130a0a564a2`입니다.

| 작업자 | 기준 시간 중앙값 (ms) | 후보 시간 중앙값 (ms) | 기준 RSS 중앙값 (MiB) | 후보 RSS 중앙값 (MiB) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 541.44 | 559.65 | 64.80 | 64.88 |
| 2 | 507.84 | 487.76 | 65.05 | 65.98 |
| 4 | 482.97 | 503.35 | 65.95 | 67.23 |
| 8 | 474.66 | 474.59 | 67.41 | 69.13 |

[정렬 출력 원시 관측](assets/2026-12-05-p2-m1/committed-sorted.json)

같은 Native 빌드의 256 MiB 희소 단일 행도 Raw·Auto 텍스트와 JSON Lines로
대조했습니다. 각 조합에서 첫 출력과 전체 바이트를 한 번 관측했습니다.
[텍스트](assets/2026-12-05-p2-m1/next-text256.json) ·
[JSON Lines](assets/2026-12-05-p2-m1/next-json256.json)

### Node와 브라우저

matcher 변경을 반영한 WASM은 현재 지역 조합 5,040개에서 기존 좌표 해시
`d0575fb305b51faf1b2c493d7ddd396aa974b2dbdd3179d2aef27ccd9efcd189`와
일치했습니다. 자연 교정 22개 사례의 세 정책에서 전체 행, 상태, 원래 정답과
계약 보정 지표가 모두 기존 관측과 일치했습니다. WASM과 사이트를 빌드한 트리는
`78bda796b47695e5f74337b63aa9003fa9942227`입니다. 이후의 공통 레코드 변경은
Native 파일 검색 계층에 적용됩니다. 사이트 SEO 검사에서 67개 경로와 두 언어가
통과했고, Chrome 미리보기에서 한국어·영어 아키텍처 문단과 Playground 검색 결과를 확인했습니다.
[지역 비교](assets/2026-12-05-p2-m1/committed-locality.json) ·
[자연 교정](assets/2026-12-05-p2-m1/committed-natural.json)

### 공통 레코드 후보의 반환 검증

| 입력 | 반환 검증 |
| --- | --- |
| 복합 Markdown | 파일, stdin, 형식 힌트 유무를 달리한 Node WASM에서 46,001개. 전체 UTF-8 좌표와 원문 조각 해시 `25388c183bdeba2b7ce529fc751248a8830556170d8a5a621d72beb72dd9e1dc` 일치 |
| 단일 물리 행 | Raw와 Auto에서 1,000,001개. 일반 텍스트와 설명의 전체 해시가 기존 관측과 같고 JSON Lines의 모든 atom 위치가 기대 좌표와 일치 |
| 8 MiB 밀집 Raw Precise | 116,508개 구, 233,016개 atom. `verification-limit`과 종료 2, 인코딩 필드를 확인한 상세 JSON 전체 해시 일치. 후보 RSS 중앙값 84.61 MiB |
| 4 MiB 밀집 Fuzzy+Precise | Auto 689,580,999바이트와 Text 459,617,862바이트의 전체 상세 JSON 결과 및 종료 상태 일치. 후보 RSS 각각 112.72·101.77 MiB |
| 16·64 MiB 링크 | Text의 표시 텍스트 1건과 목적지 0건, Auto의 목적지 Raw 결과 1건. 상태 및 종료 코드 일치 |

[복합 Markdown](assets/2026-12-05-p2-m1/next-reference-regions.json) ·
[단일 행 열거](assets/2026-12-05-p2-m1/next-enumeration.json) ·
[밀집 Precise](assets/2026-12-05-p2-m1/next-precise.json) ·
[Auto·Text 상세 JSON](assets/2026-12-05-p2-m1/next-detail.jsonl) ·
[링크](assets/2026-12-05-p2-m1/next-links.jsonl)

같은 Native 빌드에서 UTF-8 1 MiB 위키 입력의 Smart·Literal 16조건을 예열 1회,
교대 5회로 비교했습니다. 모든 조건의 결과와 상태가 일치했습니다. Smart 전체 시간
중앙값은 평문 Raw에서 −0.67%~+4.07%, 평문 Auto에서 −1.96%~−0.47%,
Markdown Auto에서 −1.80%~+0.06%였습니다. 단일 행 Literal의 네 조건에서는
11.04%~18.08% 비용이 증가했습니다. 256 MiB 여러 줄 Raw Literal은 같은 256건과
종료 0을 반환했으며 기준 51.49 ms, 후보 62.58 ms, 후보 RSS 8.58 MiB였습니다.
[일반 UTF-8 검색](assets/2026-12-05-p2-m1/next-smart-cli.jsonl) ·
[256 MiB 여러 줄 Literal](assets/2026-12-05-p2-m1/next-literal256.jsonl)

64 MiB 밀집 Auto Fuzzy+Precise count는 1건, 종료 0이었고 최대 RSS는 109.98 MiB였습니다.
이 검사의 실행 시간 167.72초는 동일 입력의 단일 완료 관측입니다. 256 MiB Raw
페이저는 터미널에서 첫 일치와 마지막 일치로 이동하고 정상 종료했습니다.
독립 두벌식 2,622건의 전체 반환, 원래 정답 및 계약 보정 지표를 담은
`score-dubeolsik-independent-2.mjs` 출력의 SHA-256은 P1 관측과 같은
`b0d9b2520528520a1af7ac5be84147d66057f0a0a1749fd13b53bc3639bf34e5`였습니다.
[64 MiB 밀집 Auto](assets/2026-12-05-p2-m1/next-dense-auto64.json) ·
[256 MiB 페이저](assets/2026-12-05-p2-m1/next-pager256.json)

### 통합 후보 배포 산출물 크기

[기준선](2026-12-05-p2-m1-baseline.md#배포-산출물-크기)과 같은 gzip 레벨 9와
Brotli quality 6을 적용했습니다. Full POS, component, 문형의 체크섬은 기준과 같습니다.

| 산출물 | 원본 (B) | gzip (B) | Brotli (B) |
| --- | ---: | ---: | ---: |
| Native CLI | 14,430,192 | 4,508,293 | 3,507,881 |
| npm WASM | 3,967,208 | 1,314,554 | 1,087,082 |

[산출물 체크섬 및 원시 관측](assets/2026-12-05-p2-m1/next-sizes.jsonl)

### Apple M1 UTF-8 SIMD 검증

Windows 입력 커밋 `fa54d006513fe2b66a35d3fbdc408b9931ccde0d`을 M1 matcher와
Auto 수정에 결합했습니다. 측정 커밋은 `a5bdadb4f9dc4fdeeeac481b0f6e89671c692fd0`,
트리는 `2e6741010b3bdb669cd8882f22243bd5864bf252`, Native 실행 파일 SHA-256은
`96168e53691525808cb8af1530c708d9560b0a240198056881767706cdd4660e`입니다.
공통 레코드 후보 `2f9b7f43`와의 제품 코드 차이는 UTF-8 검증 함수 두 호출에
사용하는 구현과 해당 의존성입니다.

사이트의 고정 1 MiB 위키백과 UTF-8 원문을 256번 이어 만든 파일에서 일치가 없는
Raw Literal count를 실행했습니다. 예열 1회와 측정 5회에서 빌드 순서를 바꿨습니다.
세 빌드의 stdout은 `0\n`, 종료 코드는 1이며 전체 출력 해시와 진단이 일치했습니다.

| 인코딩 | `main` 시간 중앙값 (ms) | 직전 후보 시간 중앙값 (ms) | SIMD 시간 중앙값 (ms) | SIMD RSS 중앙값 (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Auto | 642.15 | 867.73 | 485.01 | 9.86 |
| UTF-8 명시 | 786.80 | 867.13 | 484.68 | 9.86 |

256 MiB ASCII 여러 줄 Literal은 같은 256건을 반환했습니다. 중앙값은 기준
48.28 ms, SIMD 후보 58.41 ms로 21.0% 증가했고 후보 RSS는 8.56 MiB였습니다.
1 MiB 위키 입력의 16조건에서 Smart 시간 중앙값은 −3.83%~+1.35%, Literal은
−2.28%~+7.30% 변했습니다. 모두 검색 결과와 종료 상태가 일치했습니다.
256 MiB 희소 단일 행의 Raw·Auto도 종료 0이었고, 인코딩 필드를 확인한 JSON Lines
268,435,882바이트가 각 기준과 일치했습니다.

M1에서 검색 단위 테스트 82건과 CLI 단위·통합 테스트 149건이 통과했습니다.
유효한 한글과 이모지, UTF-8 surrogate, overlong 시퀀스, 고립된 연속 바이트,
EOF의 미완성 시퀀스를 13개 바이트 위치의 Raw·Auto stdin에 넣어 비교했습니다.
유효 입력 26건과 잘못된 입력 104건의 stdout, stderr와 종료 코드가 직전 후보와 일치했습니다.

```sh
KFIND_BENCH_DECODER_REFERENCE=PREVIOUS_CLI scripts/benchmark-run.sh run --name p2-m1-simd-utf8 -- \
  node docs/benchmarks/assets/2026-12-05-execution-memory/measure.mjs \
  BASELINE_CLI SIMD_CLI RESOURCE_DIR literal-utf8 6
```

[UTF-8](assets/2026-12-05-p2-m1/simd-literal-utf8.jsonl) ·
[ASCII](assets/2026-12-05-p2-m1/simd-literal-ascii.jsonl) ·
[일반 검색](assets/2026-12-05-p2-m1/simd-smart-cli.jsonl) ·
[256 MiB JSON Lines](assets/2026-12-05-p2-m1/simd-auto-json256.json) ·
[UTF-8 경계](assets/2026-12-05-p2-m1/simd-utf8-boundaries.json)

### CP949 자동 감지 접두부

Windows의 `0311fa49dabd7a2d5fd3afdc62b6e31a8b1aabc2`를 동일한 M1 matcher와 Auto
수정에 결합했습니다. 측정 커밋은 `eaaaaecee4690047352900a37a805c9f829dd5c8`,
트리는 `7d742d67ebeb034b67aae86a145bf1a5e1e4f487`, Native 실행 파일 SHA-256은
`a404b4f2b52500d411beee37bd4fbaef15c918e85772dae4733d73737e3831c1`입니다.

Native의 CP949 첫 음절 11,172개 회귀와 검색·CLI 테스트 232건이 통과했습니다.
npm 디코더에서 같은 첫 음절 11,172개를 CP949와 UTF-8로 각각 인코딩해
원문과 선택 인코딩을 22,344건 대조했습니다. Native stdin과 npm 디코더의 경계
비교에는 양쪽 인코딩에서 유효한 `c5 b8`을 사용했습니다. 앞쪽 ASCII를
0·65,535·65,536바이트 붙인 뒤 첫 쌍 기준 오프셋 8,189~8,193에 CP949
`b0 a1`을 배치한 15건에서, 8 KiB 안의 9건은 CP949로 디코딩했습니다.
경계 이후의 6건은 UTF-8 검증 오류를 보고했습니다.

256 MiB UTF-8 파일의 Raw Literal count를 세 빌드에서 예열 1회와 교대 측정 5회로
비교했습니다. 출력과 종료 상태가 일치했습니다.

| 인코딩 | `main` 시간 중앙값 (ms) | SIMD 직전 후보 (ms) | 감지 수정 후보 (ms) | 후보 RSS 중앙값 (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Auto | 641.90 | 484.37 | 487.43 | 9.70 |
| UTF-8 명시 | 787.93 | 485.52 | 489.13 | 9.69 |

256 MiB ASCII 여러 줄 Literal은 같은 256건을 반환했습니다. 기준은 52.35 ms,
후보는 60.87 ms였고 후보 RSS는 8.45 MiB였습니다. 1 MiB 위키 입력의 16조건에서
Smart는 −5.43%~+1.10%, Literal은 −3.86%~+0.16%의 시간 중앙값 차이를 보였습니다.
16조건의 결과와 종료 상태가 일치했습니다. 256 MiB 단일 행 Raw·Auto의 전체
JSON Lines도 인코딩 필드를 확인한 뒤 기준과 일치했습니다.

[한글 전체 첫 음절](assets/2026-12-05-p2-m1/detect-npm.json) ·
[8 KiB 경계](assets/2026-12-05-p2-m1/detect-boundaries.json) ·
[UTF-8](assets/2026-12-05-p2-m1/detect-literal-utf8.jsonl) ·
[ASCII](assets/2026-12-05-p2-m1/detect-literal-ascii.jsonl) ·
[일반 검색](assets/2026-12-05-p2-m1/detect-smart-cli.jsonl) ·
[256 MiB JSON Lines](assets/2026-12-05-p2-m1/detect-auto-json256.json)
