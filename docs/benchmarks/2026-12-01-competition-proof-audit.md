# 조사 이형태와 완결 활용의 범위

[경쟁 후보 배제 근거 감사](2026-11-30-competition-proof-audit.md)의
후속 검증이다.

## 조사 이형태

`e39dae97`에서는 요청된 단일 조사 해석이 받침 조건을 위반하면
사전 근거가 없거나 형태 격자가 노드 한도를 소진해도 독립적으로 확인한
`ParticleAllomorph` 위반과 UTF-8 범위를 기록한다. 예를 들어 가상의
체언에 조사가 붙은 `제놀는`에서는 분석 범위 0..9와 조사 범위 6..9를
기록한다. `제놀은`에는 이 위반이 없다. 조사 연쇄, 비한글 어간과 다른
품사 경로가 있어 위반을 일반화할 수 없는 경우는 각각 미판정이나 독립
후보로 보존한다.

matcher와 morph 테스트 349개 및 워크스페이스 Clippy가 통과했다.
Node WASM으로 기존 UD 4,728행의 전체 반환 범위를 직전 후보
`e56b4df5`와 대조했고 모든 행이 일치했다.

## 사전 합성 용언의 평가 범위

한국어기초사전의 `들어가다`와 `들어오다`는 합성 용언 활용이다.
같은 표제어의 관형형 `들어가는`, `들어오는`, `들어간`에서
`들다`를 질의하면 사전에 정렬된 성분을 포함하는 완결 활용 전체가
Smart 반환 범위다. `짐 들어 가는 사람`처럼 띄어 쓴 경우에는 첫 용언의
활용이 그 어절에서 끝난다. [들다](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=71686)
[들어가다](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=67877&nation=eng&nationCode=6)
[들어오다](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=74105)
[국립국어원 합성 용언 답변](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=216&pageIndex=1&qna_seq=326082)

| UD 회귀 ID의 끝부분 | 원래 UTF-8 범위 | 계약상 유일한 Smart 범위 |
| --- | --- | --- |
| `entry-motion-component.entrance` | 0..6 | 0..12 |
| `entry-motion-component.passage` | 0..6 | 0..12 |
| `entry-motion-component.past` | 10..16 | 10..19 |

`53a25271`의 평가는 두 범위를 모두 기록한다. 직전 UD 차이 646건
중 음성 반환 548건, 양성 기대와 추가 반환이 함께 나온 95건,
양성 기대와 다른 범위만 나온 3건을 식별했다. 위 세 항목만 계약상
통과했고 나머지 643건의 실패 ID는 같았다. 기본 gold의 raw 차이
5/927건과 `가지라고` 계약 차이 1건, 다른 묶음의 95건도 유지됐다.

## 고정 평가와 성능

기준선 `556c329a`와 후보 `e39dae97`을 Apple M1 Max, macOS
26.6.2 (25G83), Rust·Cargo 1.97.0, Python 3.14.8에서 비교했다.
고정 음성 53,308행, 원문 GSD 9,335행, 교정 GSD 9,298행의 전체
반환 범위 해시와 [raw·contract 행렬](2026-11-30-competition-proof-audit.md#같은-명사-범위의-사전-성분-분석)은
직전 후보와 동일하다. 고정 음성 raw FP는 2,934건에서 3,565건,
FPc는 1,287건에서 1,945건으로 늘었다. 세 입력의 FNc는 모두 0건이다.

| 입력 | SHA-256 |
| --- | --- |
| 고정 음성 | `482e55d417516e8db503dbd421725fcc7affc6c6afcf5b5d42cec3bbd4d35d54` |
| 원문 GSD | `eaafbae7757dbb62c9a0ca6b370dadf0f41b53c3e3d044f21b191c2aab8e3682` |
| 교정 GSD | `bf8219e98a1774575952028702ba033b739579af8feedf4e745d5d5fe6371f56` |

양쪽의 full-pos 사전 SHA-256은
`47bb7a3a31d6985f0b31dab5632b0d0a07feefa7cd2d94f220ec5d5483ac735f`,
활용 자료는
`67e99dc49c8d74d7584b370d1ca26e2e07e30ad5dce9391a7615734fadcc668e`다.
기준선 component는
`deb0aa5bba197f594ea6b555599baa044307954cbf0679b1097f423e3c46aea8`,
후보는
`f11e0f61b9f524e2d9182d2477b1665e18a247b838f261269c75d1cedb08d5ba`다.

입력마다 양쪽을 교대로 실행했다. 새 프로세스 예열 1회 후 실측
5회의 중앙값 [최솟값, 최댓값]이다. p95는 최근접 순위로 구했다.

| 입력과 버전 | 초기화 ms | cases/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 고정 음성 기준선 | 61.299 [61.081, 61.460] | 19,599.7 [19,330.3, 19,941.3] | 0.1258 [0.1221, 0.1269] | 131,232 [130,960, 131,632] |
| 고정 음성 후보 | 61.208 [60.999, 64.051] | 20,174.6 [16,709.3, 20,257.2] | 0.1227 [0.1221, 0.1422] | 130,960 [130,688, 131,120] |
| 원문 GSD 기준선 | 60.298 [60.004, 61.048] | 28,901.7 [27,142.0, 29,338.3] | 0.0741 [0.0725, 0.0781] | 83,856 [83,776, 84,144] |
| 원문 GSD 후보 | 60.358 [60.109, 61.723] | 30,023.6 [27,886.8, 30,409.5] | 0.0721 [0.0712, 0.0770] | 83,616 [83,184, 83,968] |
| 교정 GSD 기준선 | 60.410 [60.346, 60.631] | 29,434.9 [29,394.0, 29,500.1] | 0.0720 [0.0716, 0.0723] | 84,096 [84,048, 84,144] |
| 교정 GSD 후보 | 60.200 [60.008, 60.304] | 30,707.8 [29,959.9, 30,754.4] | 0.0701 [0.0698, 0.0730] | 83,376 [83,040, 83,856] |

처리량 중앙값은 2.93~4.32% 늘고 p95 중앙값은 2.46~2.70%,
최고 RSS 중앙값은 240~720 KiB 줄었다. 고정 음성 후보의 최저
처리량과 최고 p95는 기준선 반복 범위를 벗어났다. Node WASM은
2,805,141 B로 기준선보다 302,940 B 작다. 후보 component는
37,328,505 B다.

```sh
scripts/benchmark-run.sh run --name "competition-proof-allomorph-evidence-$split" -- \
  python3 tools/morph-compare/measure-smart.py "$fixture" "$output" \
  --baseline "$old_runner" 556c329a "$full_pos" "$old_component" "$predicates" \
  --candidate "$new_runner" e39dae97 "$full_pos" "$new_component" "$predicates"
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm_dir" \
  --out-name kfind --release
cargo run --locked -p kfind-testkit --bin verify-gold -- "$full_pos" "$new_component"
```
