# 네이티브 구조화 텍스트 검색 평가

2026-12-03에 macOS 26.6.2 arm64와 Apple M1 Max에서 측정했다. Rust 1.97.0, Node.js 26.11.1을 사용했다. 기준선은 `307ee18c7a7acbff85bcccb496a4c1c5c98b3061`, 후보는 `cef6e385ec10ec83208bed6a472febe40fc5b0b2`다. [원시 관측](assets/structured-search-2026-12-03/observations.json)

## 품질과 좌표

통제 평가 33건은 양성 21건과 음성 12건이다. 동일한 문장에 공백, 줄 주석, 블록 주석, Markdown과 NFC/NFD 표현을 적용하거나 독립 영역·리터럴 대조를 넣었다. 각 질의의 token 조각 배열을 UTF-8 바이트 단위로 대조했다. 기준선이 반환하지 못한 17건과 기준선 범위가 정답과 달랐던 2건이 정확히 일치했다. 링크 목적지와 C 문자열에서 기준선 오탐 2건이 사라졌다.

자연 원문 33건은 양성 29건과 음성 4건이다. [고정한 두 프로젝트의 9개 파일](../../tools/morph-compare/real_corpus/sources.json)의 체크섬과 기존 [사례 25건](../../tools/morph-compare/real_corpus/cases.jsonl)의 발췌 위치를 검증했다. 기존 사례는 원래 계약대로 목표 바이트 범위와 겹치면 적중으로 집계하고 좌표 일치 건수를 따로 기록했다. 원문을 수정하지 않고 추가한 복합 질의 8건에는 atom별 정확한 조각 배열을 사용했다. 줄 경계나 강조에서 6건을 회수했다. 통제·자연 양쪽에서 신규 음성 오탐은 0건이다.

| 평가          | Raw TP / FP / TN / FN | Raw precision / recall / F1 | Contract-adjusted TP / FP / TN / FN | Contract-adjusted precision / recall / F1 | Token 조각 정확 일치 |
| ------------- | --------------------- | --------------------------- | ----------------------------------- | ----------------------------------------- | -------------------: |
| 통제 · 기준선 | 2 / 2 / 10 / 19       | 50.00% / 9.52% / 16.00%     | 2 / 2 / 10 / 19                     | 50.00% / 9.52% / 16.00%                   |                    2 |
| 통제 · 후보   | 21 / 0 / 12 / 0       | 100.00% / 100.00% / 100.00% | 21 / 0 / 12 / 0                     | 100.00% / 100.00% / 100.00%               |                   21 |
| 자연 · 기준선 | 18 / 2 / 2 / 11       | 90.00% / 62.07% / 73.47%    | 18 / 2 / 2 / 11                     | 90.00% / 62.07% / 73.47%                  |                   14 |
| 자연 · 후보   | 24 / 2 / 2 / 5        | 92.31% / 82.76% / 87.27%    | 24 / 2 / 2 / 5                      | 92.31% / 82.76% / 87.27%                  |                   20 |

계약 보정 검토는 0건이며 두 집계가 같다. 자연 원문에서 양성 누락 5건 중 3건은 붙여 쓴 용언 표현이고, 2건은 같은 논리적 문장에서도 품사를 생략한 첫 atom을 확정하지 못했다. 두 후자는 `n:이름 v:나타내다`, `n:스레드 v:끝나다`에서 정확히 반환했다. 목표와 겹친 4건의 기존 금표 범위에는 뒤따르는 조사·어미 등 matcher가 포함한 부분이 없어 token 끝까지의 정확 일치 수에는 포함되지 않는다. 기존 음성 2건의 오탐은 두 실행에서 같았다.

통제 사례 SHA-256은 `ce5b6cadaa8388242a9f87cb9690145d739d23569ae028682590ad6d8968827a`, 자연 사례 SHA-256은 `20e783c74455a321cf6ab80ec6f6055ee53c625027576c1012fbb69b8df4590d`이다. 전체 사례와 관측된 범위 차이는 실행기와 원시 관측에 기록한다.

## 구조 처리 방식

파일 확장자로 형식을 선택하는 `auto`와 입력 형식 직접 지정을 제공한다. 확장자 선택은 저렴하며 혼합 파일을 반복 검색하기 편하다. stdin과 혼합 문법 파일은 직접 지정해야 범위를 예측할 수 있다. 본문 문자를 추측해 형식을 정하면 해시태그, 곱셈, URL, 코드에 동일한 기호가 있을 때 의도가 달라질 수 있어 기본 경로는 원문을 검색한다.

Markdown은 CommonMark/GFM 이벤트의 원문 범위를 사용한다. 참조 링크와 강조의 여닫는 조건을 파서가 결정한다. 소스 파일은 주석과 문자열의 경계를 판정하는 경량 규칙을 사용한다. 문법 확장과 전처리기의 모든 문자열 규칙을 다루는 컴파일러 수준의 분석은 검증 범위 밖이다. 영역을 만든 뒤 기존 앵커·형태 검증·복합 질의 경로를 그대로 사용한다. 표준 표현의 형식 제거는 복구 비용에 포함하지 않는다. Rust 테스트는 같은 논리적 영역에 Syntax, Frame, Robustness를 실행해 증거와 편집 위치를 원문에 투영한다.

## 실행 시간과 메모리

같은 바이트를 stdin으로 전달하고 `--embedded --threads 1 --count --max-gap 1`을 사용했다. 각 입력과 모드에서 새 프로세스 warm-up 1회, 기준선과 후보를 번갈아 각 5회 실행했다. wall time은 Node.js가 자식 프로세스를 시작하기 직전부터 종료 후까지 측정했다. 빈 입력은 프로세스와 사전·질의 초기화를 포함한다. RSS는 macOS `/usr/bin/time -l -p`의 최대 상주 메모리다. 아래 수치는 중앙값(최솟값–최댓값)이며 count는 일치 레코드 수다.

| 입력             |              기준선 ms |                후보 ms | 시간 변화 |      기준선 RSS MiB |           후보 RSS MiB |     일치 레코드 |
| ---------------- | ---------------------: | ---------------------: | --------: | ------------------: | ---------------------: | --------------: |
| 빈 입력 시작     |    26.02 (25.71–26.32) |    25.89 (25.62–26.05) |     -0.5% | 43.50 (43.47–43.59) |    43.89 (43.84–44.00) |           0 → 0 |
| 원문 2 MiB       | 267.94 (264.98–273.99) | 267.26 (265.19–276.90) |     -0.3% | 44.58 (44.50–44.66) |    44.86 (44.72–44.97) | 41,121 → 41,121 |
| Markdown 2 MiB   |    31.69 (31.51–31.82) |    55.56 (55.19–55.95) |     75.3% | 43.84 (43.83–43.86) |    54.88 (54.80–54.89) |         0 → 955 |
| Rust 주석 2 MiB  |    28.59 (28.24–30.15) |    44.00 (43.55–45.59) |     53.9% | 43.78 (43.73–43.81) |    49.66 (49.66–49.73) |         0 → 737 |
| Markdown 16 MiB  |    71.84 (71.21–72.70) | 260.23 (258.69–267.80) |    262.2% | 43.83 (43.78–43.89) | 118.42 (118.38–118.47) |       0 → 7,640 |
| Rust 주석 16 MiB |    47.83 (47.56–48.76) | 171.49 (170.86–172.65) |    258.5% | 43.78 (43.77–43.80) |    82.86 (82.83–82.92) |       0 → 5,889 |

![입력별 CLI 실행 시간 중앙값](assets/structured-search-2026-12-03/duration.svg)

원문 입력의 동작과 count는 같았고, 실행 시간 중앙값 차이는 0.3%였다. Markdown과 Rust 주석은 원문에 없던 복합 일치를 생성한다. 두 모드는 디코딩한 파일을 버퍼링하며, Markdown은 전체 문서에서 링크 정의와 구문을 읽는다. 16 MiB에서는 기준선보다 각각 74.59 MiB와 39.08 MiB의 최대 RSS가 더 필요했다. 기본 원문 경로는 파일 스트리밍을 유지한다. 이 평가는 단일 워커의 반복 원문이며 동시 다중 파일 RSS, npm 시작 비용 및 임의의 Markdown 문서 크기의 상한은 측정하지 않았다.

| 입력             | UTF-8 bytes | SHA-256                                                            |
| ---------------- | ----------: | ------------------------------------------------------------------ |
| 빈 입력 시작     |           0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| 원문 2 MiB       |   2,097,171 | `2bde384ba6d6e8bce9bd42ae5f71d8db92fc07655b287ed9f6b49f024aaa7e1b` |
| Markdown 2 MiB   |   2,097,180 | `55cc095bd88a8055b0ad292cda9926ddab3faee081e8340ca09c979778290697` |
| Rust 주석 2 MiB  |   2,099,713 | `b23ebf399cd3af72ca96b8e2242c3034d8ce00a93d9efef7ddc264869491993c` |
| Markdown 16 MiB  |  16,777,440 | `c21cb6268d11823199e9d97754ee42b7bc7ed5e39a747127a1657f050fd2c743` |
| Rust 주석 16 MiB |  16,777,761 | `98dadf310a211779c7c2d366d69dabde43db3355ecb6dba1448a9a0fcff151ae` |

## 재현

```sh
git worktree add --detach /tmp/kfind-structured-base 307ee18c
git worktree add --detach /tmp/kfind-structured-candidate cef6e385
cargo build --manifest-path /tmp/kfind-structured-base/Cargo.toml --locked --release -p kfind-cli --bin kfind
cargo build --manifest-path /tmp/kfind-structured-candidate/Cargo.toml --locked --release -p kfind-cli --bin kfind
(cd tools/morph-compare/real_corpus && python3 verify_sources.py)
mkdir -p /tmp/kfind-structured-sources
jq -r '.sources[] | (.repository | sub("https://github.com/"; "")) as $repo | .revision as $rev | .files[].path | "https://raw.githubusercontent.com/\($repo)/\($rev)/\(.)"' \
  tools/morph-compare/real_corpus/sources.json |
  while IFS= read -r url; do curl -fsSL "$url" -o "/tmp/kfind-structured-sources/${url##*/}" || exit; done
for mode in quality performance; do
  scripts/benchmark-run.sh run --name "structured-search-$mode" -- \
    node tools/morph-compare/real_corpus/structured-search.mjs \
    /tmp/kfind-structured-base/target/release/kfind \
    /tmp/kfind-structured-candidate/target/release/kfind \
    /tmp/kfind-structured-sources "$mode"
done
```

측정 시 설치된 component 리소스의 SHA-256은 `eb59a212200441a7b37554d334541332b6dfc386a77a513c0f63c9660ba9ec42`였다. 성능 입력은 고정 원문을 지정한 바이트 수에 도달할 때까지 반복한다.
