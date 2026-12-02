# 비표준 입력 복구의 통합 검증과 실행 비용

형태 기준선은 `c3f617fb0a7e02618e669ca0bb7f2955c0dadc2d`, 복구 통합 측정은
`18cadd4bf450aa384a23169e2b6b97360f57b653`이다.
Apple M1 Max, macOS 26.6.2, Rust 1.97.0,
Node 26.11.1, wasm-pack 0.15.0에서 측정했다.

## 채택 정책과 반환 범위

Exploratory에서 공백 삽입과 제거, 부정 지정사 조건형, 조사 이형태, 융합되지 않은
연결형과 과거형의 모음 조화 복구를 검증했다. 한글 자모 한 번의 치환·삽입·삭제,
인접 음절 전치, 어절 내부의 제한된 기호 제거, 동일 음절과 모음의 반복 축소,
미래 관형형의 `ㅚ/ㅙ` 혼동도 이 정책에 포함했다. 일반 음절 삽입·삭제·치환은
정상 어미와 단어를 바꾼 오반환이 생겨 기각했다. 일반적인 단어 경계나 여러 번의
편집이 필요한 경우, 명확한 구조 증거가 없는 표기 혼동은 제품 정책에 포함하지 않았다.
Conservative에서 실제로 채택한 규칙은 없다.
[원문 평가와 비교 대안](2026-12-02-robustness-natural-pilot.md)

실제 CLI의 `설치한후`에서는 `설치한`만 반환하고 뒤에 공백을 삽입한 위치를
길이 0의 편집 범위로 기록했다. `확 인한다`에서는 안쪽 공백까지 포함했고
`지이인짜`에서는 장음화된 원문을 반환했다. `쫓아가다 보니`의 표준 적중을
확인했으며 연결 구성을 붙여 쓴 `쫓아가다보니`의 복구는 현재 유보한다.

Rust는 기존 UTF-8 원문 범위, WASM은 같은 부분의 UTF-16 범위를 반환한다.
NFC·NFD, 융합 음절 내부의 대응 불가 경계, 가상 공백, 원문에 남은 공백과 기호,
emoji 앞뒤를 대조했다. 서로 다른 위치의 표준 적중과 복구 적중을 함께 반환하며
같은 원문 범위의 표준 적중을 우선한다. 같은 분석과 편집을 만드는 규칙은 상세
근거에 함께 보존한다. 서로 다른 복구 분석이 같은 span을 지지하면 계획의 규칙 순서에
따라 대표를 고른다. [좌표와 반환 계약](../../specs/matching.md#실험용-비표준-입력-복구)

Smart·Syntax·Frame 각각에서 Off와 Exploratory를 대조했다. 세 정책의 고정 KSL
500행, 작성자 분리 KSL 33행, 기존 검토 GSD 348행의 행렬 및 추가 범위 정밀도는
같았다. 별도 통제 입력에서 복구 입력과 인접 원문을 통사 규칙이 소비한 범위,
문형 사용 여부와 UTF-16 투영을 확인했다. 문형 자료 없이 Robust를 실행하고
문형 자원을 전달한 실행에서는 같은 자원을 두 번 사용할 수 있었다.

기존 hard-negative 45행은 Off와 Exploratory의 원문 반환이 모두 같았다.
raw 행렬은 0/12/33/0, P/R/F1은 0.00/—/0.00%이고, 검토 5건을 적용한
계약 행렬은 5/7/33/0, P/R/F1은 41.67/100.00/58.82%였다.

## 표준 결과 검증

기존 원문 71,941행, 감사 762행, 무품사 1,000행, Query matrix 2,592행,
생산적 문법 652/208행, 기술 문장 25행의 반환 범위를 기준과 대조했다.
현행 생성기의 Query matrix 2,604행도 동일한 입력에서 두 빌드의 반환과
품사 계획이 같았다. 원래 2,592행의 SHA-256은
`b5dd6b8fd71533cce8aa4d6029c8005a2b891c997e0fb0ad9fdd98c735224b5c`이다.
모의 복구 32회와 독립 영화 리뷰 167작업의 기존 정밀 반환을 보존했다.
영화 리뷰의 `울음`은 파생 명사 분석으로 남겼으며 `욺`과 조사 결합의
명사화 경로를 별도로 확인했다.
[국립국어원 명사형 설명](https://www.korean.go.kr/front/mcfaq/mcfaqView.do?mcfaq_seq=5630&mn_id=)

독립 구조 237문장의 직접 관계 436/206/55 및 F1 76.96%, 역할 후보
1,423/1,815/38 및 포함률 97.40%를 재현했다. 전체 328문장의 직접 관계
617/285/74 및 역할 후보 1,927/2,472/56도 일치했다.
Workspace 전체 기능 테스트, 전체 기능·대상 Clippy 및 Python 97개를 통과했다.
기존 strict gold는 기준과 같은 차이로 종료 코드 1을 반환했다.
reviewed-differences 실행은 927건의 gold를 검증하고 종료 코드 0을 반환했다.

## Rust 고정 원문 성능

500행의 각 정책을 새 프로세스로 예열 1회, 측정 5회 실행했다. 각 실행의 개별 질의를
정렬해 nearest-rank p50·p95를 얻고, 다섯 결과의 중앙값과 범위를 집계했다.
RSS는 `/usr/bin/time -l`의 최대 resident set size를 MiB로 바꿨다.

| 지표 | Off 중앙값 (최소–최대) | Conservative 중앙값 (최소–최대) | Exploratory 중앙값 (최소–최대) |
| --- | ---: | ---: | ---: |
| 초기화 ms | 67.02 (66.32–67.42) | 66.29 (65.33–66.61) | 64.77 (64.56–65.20) |
| 처리량 행/s | 24,271 (23,966–25,398) | 22,692 (21,459–24,509) | 7,360 (7,220–7,512) |
| p50 ms | 0.02733 (0.02575–0.02763) | 0.02871 (0.02642–0.02904) | 0.03879 (0.03663–0.03929) |
| p95 ms | 0.10504 (0.09663–0.11217) | 0.11725 (0.10633–0.13458) | 0.44837 (0.43404–0.46075) |
| 최대 RSS MiB | 63.86 (63.83–63.98) | 64.28 (64.14–64.42) | 65.77 (65.52–65.89) |

기존 앵커를 조회하고 각 적중에서 길이가 제한된 분석 창을 얻는다. 같은 편집을 검증하는
긴 앵커를 줄이고, 표준 반환이 어절 전체를 덮는 경우 일부 복구 분기를 건너뛴다.
그림자 실행에서 복구 형태 검증은 213회, 계획 한도 도달은 0건이었다.
표준 검증 후보가 있는 206행에서 후보 증폭은 중앙값 1×, p95 3×, 최대 15×였다.
표준 검증 후보가 없는 294행 중 46행에서 복구 검증이 있었다.
앵커·검증·한도 횟수와 전체 실행 비용을 집계했다. 좌표 투영과 중복 제거는
개별 wall clock 단계로 분리하지 않았다.

같은 500행을 별도로 실행한 Syntax Precision의 p95는 0.1220→0.5248 ms,
처리량은 21,980→6,621 행/s, 최대 RSS는 64.53→66.16 MiB였다.
Frame Precision은 0.1295→0.5425 ms, 20,373→6,305 행/s,
82.91→84.44 MiB였다. 초기화 중앙값은 Syntax에서 69.99→68.76 ms,
Frame에서 79.28→80.41 ms였다.

별도의 100 MiB 반복 비표준 CLI 실행을 macOS `sample`로 8초간 관측했다.
메인 스레드 5,866개 스택 중 1,937개가 가장 많이 실행된 복구 검증 분기에서
형태 검증기를 통과했다. 같은 분기 아래 선어말 어미 검증의 스택은 1,004개였다.
앵커 탐색, Unicode 정규화, 편집 창 작성, 최종 배열 정렬도 스택에 나타났다.
이 수치는 호출 경로를 포함한 표본 횟수이며 각 단계의 독립 시간은 아니다.

일치 분석 문자열 하나의 형태 검증을 재사용하는 별도 대안은 2 MiB 반복 입력에서
새 프로세스 예열 1회 및 측정 5회로 실행했다. 비표준 입력에서 1.15→0.99초,
표준 입력에서 0.25→0.26초였고 두 입력의 반환은 각각 55,188건으로 같다.
이 반복 workload만으로 다양한 입력에서의 이득과 채택 성능 기준을 입증할 수 없어
현재 빌드에 포함하지 않았다.

## 배포 크기와 소비자 설치

| WASM 빌드 | Node·bundler 각각의 WASM B | Node / bundler tarball B |
| --- | ---: | ---: |
| Core | 2,555,933 | 기본 npm 패키지에 통합 |
| Core + Robust | 2,638,138 | 931,005 / 931,008 |
| Contextual | 2,739,263 | 기본 Contextual npm 패키지에 통합 |
| Contextual + Robust | 2,771,259 | 1,003,829 / 1,003,844 |

Core와 Contextual의 WASM은 기준 산출물과 동일했고 `compileRobust`가 빠져 있다.
Robust 독립 빌드는 Contextual이나 1,681,104 B의 문형 자료를 가져오지 않는다.
기본 `@kfind/kfind`와 `@kfind/contextual` tarball은 각각 15,150,437 B와
1,946,342 B였다. 기본 두 이름과 별도 실험 빌드를 로컬에서 각각 pack 및 install했다.
실험 빌드에서 생성한 TypeScript 선언으로 검사하고 Node와 Chrome 번들에서
실제 NFC·NFD 및 좌표 결과를 확인했다. npm 공개 게시와 레지스트리 다운로드는 수행하지 않았다.

## 설치한 Node WASM의 문서 검색

프로세스 예열 1회, 측정 5회를 수행했다. 각 측정은 생성·compile 후 첫 호출과
동일 문자열 21회 검색을 수행했다. p50과 p95는 실행별 nearest-rank 중앙값이며,
아래 값은 측정 5회의 중앙값이다. 반복 입력은 부정 지정사 `아니다`를 질의했다.
Kaist는 중복 문장을 제외한 원문에서 짧고 빈번한 `있다`, KSL은 원천의 오타
표시가 있는 중복 없는 문장에서 희소 질의 `스노클링` 및 복합 질의
`(n:사람 | n:학교) v:하다`를 사용했다. KSL에서는 component 자원을 로드했다.

| 입력과 질의 | 크기 | 표준 p95 ms | Off p50 / p95 ms | Exploratory p50 / p95 ms | Off → Exploratory 반환 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 반복 표준 NFC | 4 KiB | 2.409 | 1.317 / 1.736 | 1.646 / 2.094 | 107 → 107 |
| 반복 비표준 NFC | 4 KiB | 0.794 | 0.713 / 0.818 | 2.783 / 7.063 | 0 → 107 |
| 반복 표준 NFC | 128 KiB | 30.901 | 14.621 / 21.992 | 19.484 / 29.567 | 3,449 → 3,449 |
| 반복 비표준 NFC | 128 KiB | 11.070 | 10.223 / 11.500 | 77.894 / 79.438 | 0 → 3,449 |
| Kaist 짧은 질의 NFC | 4 KiB | 0.335 | 0.122 / 0.202 | 0.550 / 0.732 | 9 → 12 |
| Kaist 짧은 질의 NFD | 4 KiB | 0.475 | 0.167 / 0.252 | 0.810 / 0.948 | 5 → 5 |
| Kaist 짧은 질의 NFC | 128 KiB | 7.112 | 2.910 / 4.667 | 7.532 / 12.601 | 365 → 415 |
| Kaist 짧은 질의 NFD | 128 KiB | 6.701 | 4.065 / 5.921 | 17.995 / 20.903 | 148 → 163 |
| KSL 희소 질의 NFC | 4 KiB | 0.015 | 0.008 / 0.019 | 0.024 / 0.093 | 0 → 0 |
| KSL 희소 질의 NFD | 4 KiB | 0.014 | 0.008 / 0.016 | 0.041 / 0.106 | 0 → 0 |
| KSL 희소 질의 NFC | 128 KiB | 0.242 | 0.153 / 0.219 | 0.520 / 0.582 | 0 → 0 |
| KSL 희소 질의 NFD | 128 KiB | 0.444 | 0.278 / 0.327 | 1.263 / 1.364 | 0 → 0 |
| KSL 복합 질의 NFC | 4 KiB | 1.296 | 0.714 / 0.844 | 0.711 / 0.846 | 4 → 4 |
| KSL 복합 질의 NFD | 4 KiB | 1.074 | 0.853 / 0.982 | 0.786 / 0.963 | 1 → 1 |
| KSL 복합 질의 NFC | 128 KiB | 17.233 | 12.420 / 17.195 | 12.974 / 18.273 | 31 → 31 |
| KSL 복합 질의 NFD | 128 KiB | 23.956 | 21.140 / 23.588 | 21.209 / 24.222 | 7 → 7 |

128 KiB 반복 비표준 입력에서 Off와 Exploratory의 초기화는 23.91→25.40 ms,
질의 compile은 8.61→9.72 ms, 최대 RSS는 164.3→186.0 MiB, 마지막 WASM
메모리는 3,328→5,696 KiB였다. KSL 희소 질의의 128 KiB NFC에서는
component를 포함한 초기화가 177.40→179.25 ms, WASM 메모리는
39,744→40,064 KiB였다.

| 입력 | 4 KiB SHA-256 | 128 KiB SHA-256 |
| --- | --- | --- |
| 반복 표준 NFC | `d61fbcb43d34ae20d5d28a83c50d92089cd7127654946c78cfd874dc041884f2` | `3168f7a681afe9e6d86fbd4b1af1343cd4c0ff0b87ed83858bbcd4033bc9fc2e` |
| 반복 비표준 NFC | `eff5f355c2d5ca68a28708df947911b05263381f7cae9453e774df5ec348a41b` | `69cd0d7a706340bd708e039f5df893ffecea2399778c21455213ae949dbc2691` |
| Kaist NFC | `91487d137ffd2f7100825966c74c2f2fb350ab71f59e4f45de0992ae6b0a3b2f` | `5dda97ae36e115aebd08ddfe5154387fd1df8a67117665f64e93c9aa61d303c6` |
| Kaist NFD | `050b8ed8b0894beb4db1c9bcaae40bbf4e97eff2f088588436f19f3e75538de7` | `a381656a8f64282aa984b5c90444eecd2d0b1d836fb0695dfbd0dd070290a95e` |
| KSL NFC | `df232aaadbc9d015f2dfad6f6eaf43991f68ea51ed2f6d1315f465a32ba23e71` | `390c801585f6cfe4a7369acc8cd21f0df9d673745688dda94b703d29d51ab6dd` |
| KSL NFD | `97023c8d89a2fff6d73eb16aeb2f61c7b517dcea09b36a2058aecc24abd6bbdf` | `978fea30a67d3fb769a3cc322d7589eab0ff8a956db329a304221360f7bb5255` |

## 100 MiB CLI

표준·비표준 반복 문서에서 `아니다`를 `--count`로 실행했다. 같은 문서에서
정책별로 새 프로세스 예열 1회, 측정 5회를 진행했다. p95는 다섯 실행의
nearest-rank 최대값이다. 초기 복구 통합 실행본의 SHA-256은
`05dc14cd6119fadbe41aa474b85b246a4ae610561b236c6bccf0e36dabc1edc6`이었다.

| 입력 | 초기 통합 Off p50 / p95 초 | 초기 통합 Exploratory p50 / p95 초 | 반환 건수 |
| --- | ---: | ---: | ---: |
| 반복 표준 | 9.07 / 11.86 | 41.34 / 42.23 | 2,759,410 → 2,759,410 |
| 반복 비표준 | 5.48 / 5.84 | 49.87 / 50.64 | 0 → 2,759,410 |

표준 어절의 복구 분기를 생략하는 최종 후보에서 표준 문서 p50은 9.76→12.93초,
p95는 9.87→13.62초였다. 중앙 처리량은 10.25→7.73 MiB/s, 최대 RSS의
중앙값은 11.72→12.06 MiB로 바뀌었고 반환은 두 정책에서 같았다.
초기와 최종 측정 모두 길이와 체크섬이 같은 반복 입력을 사용했다.
표준 입력은 `b66e4b0a3d68d74de3bce278b3296f17d62a14f8a0dcbeb0720a8069c394b343`,
비표준 입력은 `fe59d0f013974fb3b3493c9ab0576e8d1e0fd722b3f2ba23f5a014c3b66a7931`이다.

## 재현

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
runner=tools/morph-compare/runner/target/release/morph-benchmark-runner
"$runner" robustness full-pos exploratory "$ksl500" "$exploratory"
"$runner" robustness full-pos exploratory "$ksl500" "$shadow" shadow
"$runner" robustness full-pos exploratory "$ksl500" "$syntax" syntax
"$runner" robustness full-pos exploratory "$ksl500" "$frame" "$frames"
cargo build --locked --release -p kfind-cli --features robust,contextual-evidence --bin kfind-robust
target/release/kfind-robust 아니다 "$input" --policy exploratory --pos adjective --count
python3 tools/morph-compare/recovery/make-document.py 131072 NFC repeated '답이 아니다면 다시 고친다.' > "$input"
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm" --out-name kfind --release -- \
  --locked --no-default-features --features robust
node tools/morph-compare/recovery/measure-wasm.cjs "$wasm/kfind.js" "$input" 아니다 adjective exploratory canonical
```
