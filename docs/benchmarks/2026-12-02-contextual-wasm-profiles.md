# Core와 Contextual WASM 빌드 산출물

기준은 `69b6434e411612afaeeedc55b768d7518b80bcfa`다. 후보는 같은 Rust
소스를 가지고 아래의 프로필 빌드 명령으로 생성했다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, wasm-pack 0.15.0, Node.js 26.11.1을
사용했다. gzip은 Node 기본 압축 수준, Brotli는 품질 6이다.

| 프로필 | WASM 원본 B | gzip B | Brotli B | JS glue B (bundler / Node) | 공개 선언 B |
| --- | ---: | ---: | ---: | ---: | ---: |
| 기준 및 후보 Core | 2,555,767 | 892,984 | 755,838 | 18,934 / 20,220 | 2,817 |
| 후보 Contextual | 2,678,372 | 943,044 | 799,141 | 22,774 / 24,107 | 3,258 |

두 target의 WASM은 같은 프로필 안에서 SHA-256이 같았다. 기준과
후보 Core는 WASM, JavaScript glue와 TypeScript 선언까지 바이트
단위로 일치했다. 검색 실행 비용은 같은 산출물로 판단했으며 이 변경에서
별도의 검색 시간 표본을 수집하지 않았다.

- Core WASM SHA-256 `c5a882b68f50d219181a6696b334dc3b9cb92d57b940699cec57fdefddf07c53`
- Contextual WASM SHA-256 `5efc5970665c9cffea08dc5e089afd05065868429ebd861bd22715b3401f9583`

Core의 Node·bundler 공개 값은 `Kfind`와 `Matcher`다. Contextual은
`ContextualMatcher`, `PredicateFrameResource`, `Kfind.compileContextual`을
추가한다. dependency graph에서 Contextual에만 WASM, Rust 바인딩, matcher의
`contextual-evidence`와 morph의 `syntax-diagnostics`가 나타났다. 두 바이너리에서
외부 성분, Full POS, 문형 파일의 헤더가 발견되지 않았다. 이 빌드는
외부 입력 데이터를 읽지 않는다.

```sh
for target in bundler nodejs; do
  wasm-pack build crates/kfind-wasm --target "$target" \
    --out-dir "$PWD/target/profile-baseline/$target" --out-name kfind --release -- --locked
done
scripts/build-wasm-profiles.sh core
scripts/build-wasm-profiles.sh contextual
```
