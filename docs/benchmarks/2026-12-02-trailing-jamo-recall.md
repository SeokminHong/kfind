# 어절 끝 자모 오류 복구

기준 제품은 `8421e161`이며 비용 대조의 실행본은 복구 추적을 도입한
`bfe6c3dd`다. 어절 끝에 붙은 호환 자음 하나와 체언 다음 조사 음절에서 빠진
받침을 복구한다. 두 경우 모두 편집 후 어절 전체를 표준 질의로 검증한다.
반환 범위에는 편집된 원문 위치를 포함하고 형태 core와 편집 위치를 각각 보존한다.
[검색 사양](../../specs/matching.md#실험용-비표준-입력-복구)

## 정확한 원문 범위

고정 KSL 누락에서 `점ㅇ`에는 `점` 앵커가 있지만 편집 전이가 없었다.
후보는 `29..35`를 반환하고 원문 편집 `32..35`를 기록한다.
체언 앞부분이 같은 `정책으`는 조사의 받침이 빠진 사례다.
제품은 `34..43`을 반환하고 `40..43`에 `은`을 복원한 근거를 남긴다.
`을`을 복원한 후보도 검색 조건을 충족한다. 원문 범위 점수는 두 후보가 같다.
행렬은 TP/FP/TN/FN이다. 계약 검토는 각 행 0건이며 원본과 계약 값이 동일하다.

| 입력·기준 | 기준선 행렬 · P/R/F1 (%) | 후보 행렬 · P/R/F1 (%) | 복구 FN / 신규 FN / 신규 FP |
| --- | ---: | ---: | ---: |
| 고정 KSL 500 · 겹침 | 210/1/249/40 · 99.53/84.00/91.11 | 212/1/249/38 · 99.53/84.80/91.58 | 2/0/0 |
| 고정 KSL 500 · 완전 일치 | 146/1/249/104 · 99.32/58.40/73.55 | 148/1/249/102 · 99.33/59.20/74.19 | 2/0/0 |
| 자모 보류 10 · 완전 일치 | 0/0/5/5 · —/0.00/0.00 | 5/0/5/0 · 100.00/100.00/100.00 | 5/0/0 |
| 기존 KSL 보류 33 · 완전 일치 | 10/0/8/15 · 100.00/40.00/57.14 | 10/0/8/15 · 100.00/40.00/57.14 | 0/0/0 |
| GSD 대조 348 · 완전 일치 | 158/54/136/0 · 74.53/100.00/85.41 | 158/54/136/0 · 74.53/100.00/85.41 | 0/0/0 |

고정 평가의 표적 겹침 적중은 67/100→69/100, 표적 완전 일치는
24/100→26/100이다. 기존 KSL train 22행·dev 20행과 통제 쌍 27행의
전체 반환 범위는 일치했다.
겹침 누락 38건 중 앵커만 적중한 행은 2건, 원천 경쟁만 기록된 행은
4건이다. 단독으로 관측된 편집 후 질의 미적중은 14건, 편집 미지원은 8건이다.
두 관측이 모두 있는 행은 10건이다.
겹침 적중 중 완전 일치하지 않은 64행은 모두 gold 안의 더 짧은 범위를 반환했다.
각 범위를 제품의 형태 core 또는 주석 경계 문제로 볼지는 추가 원문 검토가 필요하다.
[개별 사례 표](2026-12-02-recall-first-audit.md#고정-ksl의-겹침-누락-40건)

### 자연 원문 보류

Korean-KSL r2.18 train·dev·test와 Korean-GSD·PUD r2.18 test의 문장에서
한글 음절 직후에 호환 자음 하나가 붙고, 어절이 끝나는 위치를 검색했다.
KSL 원문 11행에서 나왔고 두 쌍은 중복 문장이다. GSD·PUD에서는 0행이었다.
원래 KSL fixture와 작성자 후보 그룹·정규화 문장이 겹치지 않고, 자음 하나만 지워
원문의 분석과 같은 형태를 얻을 수 있는 두 문장을 보류했다. 두 문장에는
각각 다른 표제어의 음성 질의도 있다. 복합 오류, 이름의 불명확한 표기와 중복
문장을 보류 평가에 더하지 않았다.
[원천과 라이선스](https://github.com/UniversalDependencies/UD_Korean-KSL/tree/r2.18) ·
[보류 검토 목록](../../tools/morph-compare/recovery/ksl-jamo-holdout.tsv)

보류의 `사람ㅇ`과 `사형죄를ㄹ`은 기존 반환이 자음 직전에 끝났다.
두 사례 모두 그 범위와 새 전체 원문 범위를 반환한다. 겹침 적중은 2/2로
같고 완전 일치가 0/2에서 2/2로 바뀌었다. 보류 표본의 양성과 음성은
각각 2개다. 조사 받침 실험은 KSL train·dev·test에서 오타로 표시된 체언의
미분석 종결 음절을 검색했다. 조사 받침만 복원되는 사례 중 기존 fixture와
작성자·문장이 겹치지 않는 `영화르`, `스트레스르`, `테니스르`의 세 문장과
인접 형태의 음성 질의를 추가했다. 전체 보류에서 양성과 음성은 각각 5개다.

다른 후보로 격식체 종결 어미 첫 음절의 생략을 시험했다. 무제한 복구는
`즐겁니다`를 `즐겁습니다`로 복구했지만 `잡니다`처럼 다른 표제어의
표준 결합도 후보가 될 수 있다. 일반 어절 분석과 복원 어간을 각각 사용해
경쟁을 확인한 두 정책은 관측된 양성도 유보했다. 이 전이는 제품에 채택하지 않았다.

## 실행 비용과 소비자 확인

Apple M1 Max, macOS 26.6.2, Rust 1.97.0 release, Node 26.11.1,
wasm-pack 0.15.0, Chrome 158에서 실행했다. Rust와 Node는 순서를 교대해
별도 프로세스로 예열 1회 및 5회 측정했다. 표는 중앙값 [최소, 최대]다.
초기 실행 비용 표의 후보는 어절 끝 호환 자음 전이를 도입한 `fdfe04a3`다.

| 고정 KSL 500행 | 기준선 | 후보 |
| --- | ---: | ---: |
| 초기화 ms | 64.66 [63.04, 89.58] | 65.92 [63.49, 70.07] |
| 검사 행/s | 7,190 [7,047, 7,756] | 7,304 [6,838, 7,472] |
| 사례별 p95 ms | .444 [.421, .451] | .455 [.432, .481] |
| 최대 RSS MiB | 65.78 [65.64, 66.08] | 66.05 [65.78, 66.22] |
| 복구 형태 검증 | 213 | 214 |

후보의 처리량 중앙값은 +1.6%, p95는 +2.5%였다. 측정 범위가 겹친다.
복구 형태 검증 추가 1회는 고정 양성의 새 원문 적중이다.

| 실행 환경·128 KiB NFC | 기준선 p95 ms | 후보 p95 ms | WASM 메모리 MiB |
| --- | ---: | ---: | ---: |
| Node · 반복 표준 | 32.63 [20.11, 74.14] | 20.39 [20.13, 65.26] | 40.56 → 40.56 |
| Node · 반복 비표준 | 198.95 [100.77, 274.64] | 110.68 [103.09, 242.41] | 41.75 → 41.75 |
| Chrome · 반복 표준 | 297.50 [18.70, 2430.00] | 199.90 [19.10, 813.40] | 40.56 → 40.56 |
| Chrome · 반복 비표준 | 102.60 [100.30, 103.40] | 102.50 [101.90, 813.20] | 41.75 → 41.75 |

각 실행에서 초기화·compile 이후 첫 조회와 21회 조회를 기록했다.
표의 p95는 21회 최근접 순위다. Chrome은 1200×859 CSS px, DPR 2의
같은 탭에서 바이너리별 새 WASM 인스턴스를 사용했다. 네 조건 모두 3,449건을
반환했다. 브라우저 지연 시간 분포의 변동이 커 속도 개선을 판정하기 어렵다.
브라우저 메모리는 선형 메모리다. Node 최대 RSS 중앙값은 표준
229.28→227.80 MiB, 비표준 226.64→224.86 MiB였다.

Core WASM은 양쪽 2,555,933 B이며 SHA-256이 같다. Contextual + Robust WASM은
Node·Chrome 각각 2,776,155→2,774,789 B다. Rust, CLI, Node·Chrome WASM에서
자음이 포함된 원문 범위와 형태 core를 대조했다. Chrome의 NFC·NFD에서 일반
검색과 Syntax Precision의 UTF-16 범위가 일치했고, Node에서 기존 Frame
Precision과 오류 복구 좌표 검사도 함께 통과했다.

### CLI의 반복 입력

2 MiB 입력에서 `아니다`를 `--count`로 실행했다. 모드별로 새 프로세스 예열 1회와
측정 5회를 수행했다. 선행 전체 비교에서 비표준 입력의 전체 자원 p50이
4.66→5.54초였고 범위가 겹쳤다. 같은 비표준 입력과 설정에서 두 빌드만
교대로 실행한 별도 배치에서는 다음 값을 얻었다.

| 비표준 입력 자원 | 기준선 초 | 후보 초 | 기준선 → 후보 최대 RSS 중앙값 MiB |
| --- | ---: | ---: | ---: |
| 내장 | 1.16 [1.06, 1.18] | 1.15 [1.05, 2.17] | 14.27 → 14.31 |
| full POS + component | 4.51 [4.38, 4.58] | 4.58 [4.40, 4.59] | 67.41 → 67.39 |

복구 정책은 양쪽 모두 55,188건을 반환했다. 전체 비교에서 반복 표준 Off와
Exploratory는 모두 55,188건, 반복 비표준 Off는 0건이었다.
이전 100 MiB에서의 Off 대비 시간 격차는 이 변경의 개선 효과에 포함하지 않는다.

두 규칙이 포함된 `6b4fd383`도 같은 설정에서 예열 1회와 측정 5회로 재측정했다.
Rust 고정 KSL은 기준선 7,282 [7,074, 7,514]행/s, p95 .436 [.418, .439] ms,
최대 RSS 65.94 [65.70, 66.22] MiB에서 7,287 [4,728, 7,372]행/s,
.439 [.430, .700] ms, 65.94 [65.64, 66.30] MiB로 바뀌었다.
초기화는 65.98 [62.90, 66.39]→66.97 [62.90, 115.43] ms였고
복구 형태 검증은 213→216회였다.
2 MiB 내장 자원 비표준 CLI는 1.09 [1.08, 1.10]→1.11 [1.08, 1.20]초였다.
Node 128 KiB 비표준 p95는 101.87 [101.33, 115.71]→107.67 [100.58, 164.07] ms,
선형 메모리는 41.75 MiB로 같았다. 측정 범위가 겹친다.

두 규칙을 빌드한 Core WASM의 해시도 기준선과 일치했다.
Contextual + Robust WASM은 Node·Chrome 모두 2,776,836 B다.
동일한 빌드에서 NFC·NFD의 두 전이를 일반·Syntax·Frame의 Chrome 호출로
검증했다. 기존 hard-negative 45행의 전체 반환이 일치했다.

SQLite와 Node WASM 참조 fixture 12질의와 권한 범위 내 13개 원문 필드에서
직접 검색의 16개 반환과 인덱스 검색의 16개 반환이 일치했다. 원문 값,
좌표, 형태 근거와 후보 필드를 대조했다. 이 검사는 표준 Smart 후보 조회다.
고정 71,941행에서 직접 검색이 반환한 22,029행과 24,149개 범위도
Node WASM의 같은 리소스·질의 정책으로 만든 CandidatePlan을 통과했다.
원본 양성, 교정 양성, 고정 음성의 기검증 반환 중 prefilter 누락은 각각 0건이다.

## 재현

보류 fixture의 SHA-256은
`80011ff480c2c3105d76736451a13fdf6778d0396582230947ada172e3a549de`다.
리소스와 고정 KSL 500행의 생성·체크섬은
[기준선 감사](2026-12-02-recall-first-audit.md#재현)에 있다.

```sh
python3 tools/morph-compare/recovery/ksl_jamo_holdout.py "$sources" "$fixed" "$reserve" "$train" "$dev" > "$jamo"
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
"$runner" robustness full-pos exploratory "$jamo" "$out"
python3 tools/morph-compare/recovery/score.py "$jamo" "$baseline" "$out" --cases
cargo build --locked --release -p kfind-cli --features robust,contextual-evidence --bin kfind-robust
/usr/bin/time -l target/release/kfind-robust 아니다 "$cli_input" --policy exploratory --pos adjective --count
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm" --out-name kfind --release -- \
  --locked --no-default-features --features robust,contextual-evidence
node tools/morph-compare/recovery/check-wasm.cjs "$wasm/kfind.js" "$component" data/frames/krdict.kfpf
node tools/morph-compare/recovery/measure-wasm.cjs "$wasm/kfind.js" "$input" 아니다 adjective exploratory canonical
node tools/retrieval-prototype/audit-verified-fixture.mjs "$core/kfind.js" "$fixture" "$rust_results"
```

브라우저는 동일한 설정을 `--target web`으로 빌드하여
`browser-audit/`과 `browser-jamo/`에 설치했다.
`measure-wasm-web.html`, `browser-component.kfc`와 두 입력을 같은 로컬 HTTP
경로에서 실행했다. 입력 SHA-256은 표준
`3168f7a681afe9e6d86fbd4b1af1343cd4c0ff0b87ed83858bbcd4033bc9fc2e`,
비표준 `69cd0d7a706340bd708e039f5df893ffecea2399778c21455213ae949dbc2691`이다.
CLI의 2 MiB 비표준 SHA-256은
`b437ecdd88b91761d3915cf850eb2543e74862454b2f8d3c029dcfa8f23cf6a8`다.
전체 자원 조건에는 `--full-pos "$lexicon" --component "$component"`를 추가했다.
