# 부정 보조 용언 앞말의 품사와 파생 경계

`-지 않다`와 `-지 못하다`의 보조 용언은 앞말이 가리키는 동작이나
상태에 따라 동사와 형용사로 나뉜다. `맵지도 않다`와 `먹지도 않다`에서
`-지` 앞의 `맵-`과 `먹-`은 각각 형용사와 동사다. MeCab-Ko는
`하지`에서 `하`가 생략된 두 파생 품사를 `지`에 함께 싣는다. 이 분석을
앞 어절에 적용하려면 본말이 확인되어야 한다. 글자가 같은 명사 `맵`과
`먹`이 있다는 사실만으로 생략된 파생 접미사를 인정하면 보조 용언의
품사가 뒤섞인다.
[한국어기초사전 보조 동사 않다](https://krdict.korean.go.kr/m/eng/searchResultView?ParaWordNo=71581&nation=eng) ·
[한국어기초사전 보조 형용사 않다](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=71583&nation=eng) ·
[한국어기초사전 못하다](https://krdict.korean.go.kr/eng/dicMarinerSearch/search?mainSearchWord=%EB%AA%BB%ED%95%98%EB%8B%A4)

음식 맛의 `맵다`와 먹는 행위의 `먹다` 외에 `늦다`처럼 두 품사가
성립하는 앞말도 비교했다. 품사 사전과 component resource는 추측을
나타내는 `같다`와 `충실하다(充實·忠實)`를 형용사로 분류한다.
`같진`처럼 조사가 줄거나 `충실치도`처럼 어간과 어미가 줄어도
본말의 품사를 유지한다.
[한국어기초사전 같다](https://krdict.korean.go.kr/eng/dicSearch/SearchView?ParaWordNo=62076) ·
[한국어기초사전 충실하다¹](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=79530) ·
[한국어기초사전 충실하다²](https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=79531)

고정 음성·원문 GSD·교정 GSD에서 `-지/-치`에 조사 또는 축약이
붙을 수 있는 어절과 `않-/못하-/못했-`가 공백으로 이어진 표기는 각각
2,884·505·504행, 고유 문장 89·36·36개다. 71,941행의 전체 반환
범위를 비교했으며 원문 GSD의 동사 `않다` s14:3 [26, 32),
s353:10 [66, 75), s638:2 [10, 16) 세 오반환이 제외됐다.
두 버전에 같은 원문, 정답 범위와 제외 범위를 적용했으며 검토 대기는
모두 0건이다.

이전 형태 회귀에서 동사를 요구한 s353은 기존 코퍼스 검토의 형용사
판정에 맞췄다. 해당 원문의 [66, 75)에서 형용사 전체 범위와 동사
미반환을 함께 검사한다.
[GSD 보조 용언 품사 교정](../../tools/morph-compare/gsd-auxiliary-pos-annotations.tsv) ·
[원문 판정 근거](../../tools/morph-compare/raw-gsd-source-corpus-reviews.tsv)

Rust workspace, 형태 gold 927행과 스트레스 검사, 품사 사전 및
component resource 재생성을 통과했다. WASM NFC·NFD 및
Smart·Any·Token 246조합 중 기준선 Smart 오류 12조합이 정답과
일치했고 후보 Smart 82조합이 모두 통과했다. Any와 Token의 반환은
같았다.

행렬은 TP, FP, TN, FN 순서이며 지표는 precision, recall, F1의 백분율이다.

| 입력 | 원본 행렬 및 지표 | 계약 행렬 및 지표 | FPc / FNc |
| --- | --- | --- | ---: |
| 고정 음성 양쪽 | 0, 2,995, 50,313, 0 / 0, 0, 0 | 1,479, 1,406, 50,273, 0 / 51.27, 100, 67.78 | 1,408 / 0 |
| 원문 GSD 기준선 | 8,225, 0, 0, 1,110 / 100, 88.11, 93.68 | 9,033, 17, 173, 0 / 99.81, 100, 99.91 | 22 / 0 |
| 원문 GSD 후보 | 8,222, 0, 0, 1,113 / 100, 88.08, 93.66 | 9,033, 14, 176, 0 / 99.85, 100, 99.92 | 19 / 0 |
| 교정 GSD 양쪽 | 9,283, 0, 0, 15 / 100, 99.84, 99.92 | 9,280, 4, 14, 0 / 99.96, 100, 99.98 | 8 / 0 |

## 성능

Apple M1 Max, macOS 26.6.2 (25G83), Rust·Cargo 1.97.0,
Python 3.14.8에서 release Smart full-pos를 실행했다. 기준선
`a4ffad95`와 main의 `22c289ea`, 후보 `592c6f6b`와 rebase 후
`047604e2`는 각각 같은 트리다. 새 프로세스로 예열 1회와 교대
측정 5회를 수행했다. p95는 최근접 순위로 계산했다. 표는 중앙값
[최솟값, 최댓값]이다.
[고정 음성·원문 GSD 입력과 보강 용언 체크섬](2026-11-30-count-total-components.md#성능) ·
[교정 GSD 입력 체크섬](2026-11-30-spaced-proper-name-components.md#성능)

| 리소스 | 기준선 SHA-256 | 후보 SHA-256 |
| --- | --- | --- |
| 품사 사전 | `f05ee2eb5c3483b57ef33dd4308bf8e08a11b1e5cccd347cdf4a37c3d7280b99` | `8caf44ab3dea4c155cec9cba0e31fb18961187b0edb71a7e477e528d9a3adf02` |
| compact component | `36877576845d2906ed15c721a007fc44b75ac109c4e0c7d7995ac726d48c1c4b` | `06e1cdd73dc37799360cbe95d82a93fff05722627ee79cf66d78244109491ce8` |

| 입력과 버전 | 초기화 ms | cases/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 고정 음성 기준선 | 61.998 [61.928, 62.290] | 19,987.7 [16,489.2, 20,067.4] | 0.1223 [0.1215, 0.1436] | 131,392 [130,928, 131,440] |
| 고정 음성 후보 | 62.583 [62.383, 63.147] | 19,670.8 [19,536.9, 19,986.1] | 0.1256 [0.1218, 0.1263] | 131,312 [130,928, 131,408] |
| 원문 GSD 기준선 | 61.148 [60.904, 61.351] | 29,391.4 [28,650.4, 29,524.7] | 0.0735 [0.0726, 0.0743] | 83,760 [83,744, 84,080] |
| 원문 GSD 후보 | 61.914 [61.550, 62.053] | 29,496.7 [27,691.6, 29,567.2] | 0.0724 [0.0721, 0.0769] | 83,712 [83,664, 84,160] |
| 교정 GSD 기준선 | 61.065 [60.704, 61.312] | 29,358.0 [27,429.8, 29,697.9] | 0.0725 [0.0716, 0.0772] | 84,080 [84,032, 84,336] |
| 교정 GSD 후보 | 62.179 [61.655, 64.816] | 28,934.9 [25,224.9, 29,440.1] | 0.0733 [0.0726, 0.0830] | 83,984 [83,872, 84,432] |

처리량 중앙값은 각각 −1.59%, +0.36%, −1.44%였고 p95는
+2.70%, −1.50%, +1.10%였다. 세 입력에서 처리량과 p95 변동이
버전 간 차이와 비슷해 회귀 판정을 유보했다. 기본 WASM은
3,030,946 B에서 3,032,798 B로 늘었다. 품사 사전은 3 B,
compact 리소스는 12 B 줄었다.

원문 GSD 초기화 중앙값은 배포 버전 간 비교에서 0.766 ms 증가했다.
후보 실행 파일을 고정하고 두 리소스만 교체한 별도 5회 교대 측정은
61.818 [61.452, 62.359] ms와 61.678 [61.605, 61.750] ms였다.
리소스 교체만으로 같은 초기화 증가가 재현되지 않았다.

```sh
CARGO_TARGET_DIR="$runner_target" cargo build --quiet --locked --release \
  --manifest-path tools/morph-compare/runner/Cargo.toml
scripts/benchmark-run.sh run --name "negative-host-$split" -- \
  python3 tools/morph-compare/measure-smart.py "$fixture" "$output" \
  --baseline "$old_runner" a4ffad95 "$old_pos" "$old_component" "$predicates" \
  --candidate "$new_runner" 592c6f6b "$new_pos" "$new_component" "$predicates"
scripts/benchmark-run.sh run --name negative-host-startup-resources -- \
  python3 tools/morph-compare/measure-smart.py "$raw_fixture" "$startup_output" \
  --baseline "$new_runner" 047604e2 "$old_pos" "$old_component" "$predicates" \
  --candidate "$new_runner" 047604e2 "$new_pos" "$new_component" "$predicates"
```
