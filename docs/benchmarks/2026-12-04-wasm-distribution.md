# JavaScript 배포의 WASM 파일 공유

`41511db78ba40fedfa87dea56bc4be08d8e686b5`의 Rust 코드를 같은 M1 Max, macOS 26.6.2, rustc 1.97.0, wasm-pack 0.15.0, Node.js 26.11.1에서 빌드했다. 두 패키지에 같은 자료를 넣고 `npm pack --ignore-scripts --dry-run --json`으로 측정했다.

| 항목 | 기준(바이트) | 후보(바이트) |
| --- | ---: | ---: |
| Core npm 아카이브 | 16,285,237 | 14,963,408 |
| Core 설치 크기 | 56,724,258 | 50,133,870 |
| Core WASM 하나 | 6,590,401 | 6,590,401 |

Bundler와 Node의 기존 WASM은 SHA-256 `9dd319904a81134922afe250d8a8e2f40f2a63ce4e75b50f93d8766642f7c59c`로 같았다. 후보는 빌드에서 이 동일성을 검사하고 두 로더가 동일 파일을 읽도록 구성한다. 실행 코드가 바이트 단위로 동일하므로 이 비교는 아카이브 및 설치 크기에 한정한다. Core와 Contextual npm tarball을 설치한 Node·Vite 클라이언트 및 Contextual SSR을 검증했다.

공개 Core WASM에서 함수 본문 섹션은 5,747,682바이트, 데이터는 833,940바이트였다. 최적화 전 이름이 남은 빌드에서는 용언 이어짐 검증(48,539바이트), 토큰 증거 수집(22,398바이트), 조사 결합 초기화(21,581바이트)와 반복 인스턴스가 생성되는 Markdown 영역 방문 함수(대표 본문 14,666바이트)가 컸다. 최적화 전 함수 크기에는 이름과 함수 인덱스가 남아 있으며, 배포용 WASM의 같은 함수 크기는 별도로 확인해야 한다. Core에는 공개 검색이 사용하는 정밀 분석 코드가 링크되고, 실험용 `ContextualMatcher`, `PredicateFrameResource`, `compileContextual` 내보내기는 Contextual 프로파일에서 확인했다. `CARGO_PROFILE_RELEASE_LTO=thin` 실험의 최적화 후 산출물은 6,590,401바이트로 크기가 같아 빌드 설정을 유지했다.

```sh
scripts/check-npm-package.sh
scripts/check-contextual-package.sh
node docs/benchmarks/assets/2026-12-04-wasm-distribution/function-sizes.mjs \
  target/wasm32-unknown-unknown/release/kfind_wasm.wasm
```
