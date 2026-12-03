# kfind

[기술 문서와 플레이그라운드](https://kfind.pages.dev)

`kfind`는 한국어 표제어와 활용형을 파일과 메모리 문자열에서 찾는 검색
엔진입니다. 검색 질의를 한 번 형태 분석해 개수가 제한된 후보 프로그램으로
컴파일합니다. 원문에서는 고정 바이트 문자열을 찾고 일치 후보 주변의 형태를
검증합니다.

```console
$ kfind -n 걷다 src docs
docs/guide.md:12: 길을 걸어 갔다.
src/example.txt:8: 손님이 오래 걸었습니다.
```

## 제품 범위

kfind는 코드와 문서에서 한국어 형태 후보를 수집하는 query-directed text
matcher입니다. 형태 분석은 검색 계획과 일치 후보 검증에 사용하며, 결과에는 원문
span과 생성 근거를 보존합니다.

지원 범위는 다음과 같습니다.

- 명사·대명사·수사와 조사 결합
- 동사·형용사의 어미, 선어말어미와 불규칙 활용
- 지정사, 보조 용언과 제한된 복합 구조
- 등록된 생산적 파생형
- 품사 태그와 최대 간격을 갖는 순서형 구 검색
- `smart`, `token`, `any` 경계 정책
- 파일 ignore 규칙, glob, 파일 유형, stdin과 명시적 입력 인코딩
- Markdown, 문단과 소스 코드 주석의 논리적 검색 및 원문 범위 투영
- 일반 text, 문맥, 집계, JSON Lines와 provenance 출력

일치 판정은 질의 표제어의 형태와 원문에서 확인한 문법 구조에 근거합니다.
한 표면형에서 문법적으로 성립하는 분석이 여럿이면 모두 검색 후보에 포함합니다.
`v:검증하다`로 `검증했다`처럼 결합된 용언을 찾고, `검증을 수행했다`처럼
명사와 용언이 분리된 표현도 찾으려면 `n:검증`을 별도로 검색합니다.

## 설치

파일·저장소 검색에는 네이티브 CLI를 사용합니다. npm 패키지는 JavaScript API와
Node.js에서 WASM 엔진을 실행하는 경량 CLI를 제공합니다.

| 항목      | 네이티브 CLI                 | npm 경량 CLI                     |
| --------- | ---------------------------- | -------------------------------- |
| 파일 탐색 | ignore 규칙, glob, 파일 유형 | 정해진 디렉터리 제외, UTF-8 파일 |
| 검색 사전 | full POS 사용 가능           | embedded                         |
| 입력 처리 | 원문 스트리밍, 구조화 파일별 | 파일·stdin 전체 적재             |
| 일반 출력 | 일치한 줄, 선택적 문맥       | 일치한 부분 문자열               |
| JSON      | 줄·이벤트 단위               | 개별 일치 단위                   |
| offset    | byte                         | UTF-16 code unit                 |

설치 방식을 바꾸면 검색 대상과 출력 소비 코드도 점검해야 합니다.
[설치와 호환성](https://kfind.pages.dev/guide/installation)에 상세 범위를 설명합니다.

macOS와 Linux에서는 Homebrew로 CLI와 같은 버전의 형태 리소스를 설치합니다.

```sh
brew install seokminhong/brew/kfind
kfind --check-data
```

Rust 1.97 이상에서는 현재 source를 설치할 수 있습니다.

```sh
cargo install --locked --path crates/kfind-cli
```

JavaScript와 TypeScript에서는 WebAssembly 패키지를 설치합니다.

```sh
npm install @kfind/kfind@1.1.0
```

검색창의 입력은 품사 옵션 없이 컴파일합니다. Node.js는 패키지에 포함된 보강
용언과 구성 요소를 시작할 때 읽어 엔진을 재사용할 수 있습니다. 전체 품사
사전을 제공하는 배포에서는 `fullPosFileUrl`의 bytes도 `fullPos`에 전달할 수
있습니다. [리소스 로딩](https://kfind.pages.dev/reference/resources#npm-assets)

```js
import { readFile } from "node:fs/promises";
import { Kfind } from "@kfind/kfind";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "@kfind/kfind/assets";

const engine = Kfind.withResources({
  enrichedPredicates: await readFile(enrichedPredicatesFileUrl, "utf8"),
  component: await readFile(componentResourceFileUrl),
});
const matcher = engine.compile("걷다");
try {
  const text = "길을 걸어 갔다.";
  for (const match of matcher.findAll(text)) {
    console.log(text.slice(match.start, match.end));
  }
} finally {
  matcher.free();
  engine.free();
}
```

npm 경량 CLI는 설치 없이도 실행할 수 있습니다. `yarn dlx`는 Yarn 2 이상을
사용합니다.

```sh
npx @kfind/kfind 걷다 README.md
pnpm dlx @kfind/kfind 걷다 README.md
yarn dlx @kfind/kfind 걷다 README.md
```

npm match offset은 UTF-16 code unit 기준입니다. JavaScript binding은 full POS와
component asset의 경로나 URL을 추정하지 않으며, 호출자가 읽은 bytes를 명시적으로
전달합니다. `@kfind/kfind/assets`의 `componentResourceFileUrl`은 Vite 같은 browser
bundler에서 content hash가 붙은 same-origin 정적 asset URL로 변환되고, Node.js에서는
설치 package의 `file:` URL이 됩니다. SPA와 Node.js 서버 모두 같은 package 버전의
component asset을 직접 서빙할 수 있습니다. MIME, cache, CORS와 버전 교체 절차는
[resource 참조](https://kfind.pages.dev/reference/resources#npm-assets)에 정리되어 있습니다.

## 데이터베이스와 외부 인덱스

Rust의 `candidate_plan()`과 JavaScript의 `candidatePlan()`으로 원문 인덱스에서
형태 검색 후보를 선별할 수 있습니다. 인덱스는 원문 문자열을 저장하고, 최종
일치·span·provenance는 같은 matcher로 후보 원문을 검증해 얻습니다.
SQLite에서는 기존 연결의 SQL 함수로 직접 검색하거나 1–3 gram 참조 인덱스로
후보를 좁힐 수 있습니다.

- [외부 인덱스 조회 계약](docs/retrieval.md)
- [SQLite 사용 가이드](docs/sqlite.md)

## 기본 검색

```sh
# 자동 품사와 smart 경계
kfind 걷다 src docs

# 독립 어절과 파생 표제어
kfind --exact 검증하다 src
kfind --derived 검증 src

# 명시적 품사
kfind --pos noun 사용자 src

# 여러 단어 중 하나 검색
kfind '걷다 | 사용자 | 검증하다' src

# 순서형 구 검색
kfind 'n:권한 v:검증하다' src --max-gap 24

# 형태 확장 없는 문자열 검색
kfind --literal '걸어' data.txt

# 기계 판독용 출력
kfind --broad --json v:걷다 src docs
```

경로를 생략하면 pipe로 받은 stdin을 검색합니다. stdin이 대화형 터미널이면 현재
디렉터리를 검색합니다. `-`는 stdin을 명시합니다.

일반 text 결과가 화면을 넘으면 POSIX TTY와 Windows Terminal의 PowerShell에서 내장
TUI를 사용합니다. 화살표 또는 `j`/`k`로 이동하고 `q` 또는 `Esc`로 종료합니다.
`--no-pager`는 결과를 stdout stream으로 직접 출력합니다.
검색 결과가 0건이면 `--explain no-match`는 현재 질의와 옵션을 바탕으로
경계·품사·사전 설정을 확인할 재검색 옵션을 stderr에 제안합니다.

## 검색 질의

`--text`는 Markdown 표현을 해석하고, `--comments`는 주석 안에서 같은 표현을 해석합니다.
기본 검색과 `--raw`는 코드, 링크 목적지를 포함한 전체 원문을 검색합니다.
형태 질의는 같은 한글을 NFC와 NFD로 쓴 원문을 모두 검색합니다.

```sh
kfind --text 'v:검증하다' README.md
kfind --comments --max-gap 1 '입력을 검증하다' src
kfind --fuzzy '안내소' docs
kfind --precise '살다' docs
```

`--comments`는 파일 확장자를 주석 구분자 선택에 사용합니다. `--literal`과 함께
사용하면 주석의 마크업과 기호도 문자 그대로 찾습니다. [검색 범위와 예시](https://kfind.pages.dev/reference/cli#input-formats)

atom은 공백으로 구분합니다. 따옴표 안의 문자열은 하나의 literal atom이며,
백슬래시는 다음 문자를 escape합니다. 따옴표와 escape 밖의 `|`는 양쪽 구 중
하나를 찾습니다. 공백은 선택 사항이지만 shell의 pipe 해석을 막기 위해 전체
query를 따옴표로 묶습니다.

```sh
kfind 'v:걷다 | n:사용자 | n:검증' src
```

`|`는 구 전체를 선택할 수 있습니다. 예를 들어 `'(n:사과 | n:배) 가격'`은 두 선택지를 뒤의 atom과 결합합니다. 괄호는 중첩할 수 있으며, 완성 경로는 최대 32개입니다. `--max-gap`은 이어지는 atom 사이에 적용됩니다. Literal `|`, `(`, `)`는 escape하거나 인용합니다.

| 태그    | 품사    |
| ------- | ------- |
| `n:`    | 명사    |
| `pro:`  | 대명사  |
| `num:`  | 수사    |
| `v:`    | 동사    |
| `adj:`  | 형용사  |
| `det:`  | 관형사  |
| `adv:`  | 부사    |
| `j:`    | 조사    |
| `intj:` | 감탄사  |
| `lit:`  | literal |

구 atom은 같은 줄에서 순서대로 나타나야 합니다. `--max-gap`은 앞 token 끝과
다음 token 시작 사이에 허용할 Unicode scalar 수이며 기본값은 24입니다. 이
옵션은 phrase에만 적용됩니다. 전역 `--pos`와 atom 태그를 함께 사용하면 두
품사가 같아야 합니다.

## 형태 확장

| 값           | 동작                                           |
| ------------ | ---------------------------------------------- |
| `inflection` | 조사, 어미, 이형태와 불규칙 활용을 생성합니다. |
| `derivation` | 활용, 등록된 생산적 파생, 사전에서 확인한 파생 어휘를 검색합니다. |
| `literal`    | 입력 문자열만 검색합니다.                      |

기본 형태 검색은 조사 결합과 활용형을 포함합니다. `--derived`를 지정하면
파생 표제어도 찾습니다.

`--literal`은 질의 인수 전체를 원문 부분 문자열로 찾습니다. 공백과 기호를 그대로
비교하므로 `kfind --literal '**사용자**' docs`로 Markdown 구분자도 찾을 수 있습니다.

## 경계 정책

| 값      | 판정                                                     | 용도               |
| ------- | -------------------------------------------------------- | ------------------ |
| `smart` | 조사·어미 소비와 세부 품사 구성 요소를 국소 검증합니다.  | 사람의 기본 검색   |
| `token` | core 시작과 완성된 token 끝의 Unicode 경계를 요구합니다. | 독립 token 검색    |
| `any`   | 좌우 경계 없이 형태 후보의 부분 span을 보존합니다.       | 재현율 중심 자동화 |

의미 모호성은 유지합니다. 문법 구조로 구분 가능한 후보는 `smart`의 component
판정으로 제한하지만, 구조도 모호하면 지원 가능한 분석을 함께 반환합니다.

## 문맥 정밀 검색

Syntax Precision은 단일 Smart atom의 주변 통사 구조를 확인합니다. Frame
Precision은 한국어기초사전의 용언 문형을 함께 사용합니다. 이 검색은 Rust의
`contextual-evidence`, `@kfind/contextual`과 [Playground](https://kfind.pages.dev/playground)에서
선택할 수 있습니다. [패키지와 실행 예제](https://kfind.pages.dev/guide/migration-2#contextual)

## 실험용 비표준 입력 복구

Smart 단일 질의는 선택적 `robust` 빌드에서 국소 띄어쓰기, 일부 활용과 한글 오타를
복구할 수 있습니다. `exploratory`는 복구 위치의 원문 범위와 적용 규칙을 반환합니다.
두벌식 키 하나의 오류로 음절 경계가 바뀐 `아낸소`도 `n:안내소`로 찾을 수 있습니다.
`안내소데서`에는 조사까지 포함한 어절 범위와 편집 위치를 반환합니다.
연속 키가 중복된 `집어넣음으면`은 `v:집어넣다`로 어절 전체를 찾을 수 있습니다.
`off`는 표준 검색을 실행합니다.

```sh
cargo build --release -p kfind-cli --features robust --bin kfind-robust
printf '%s\n' '답이 아니다면 고칩니다.' |
  target/release/kfind-robust 아니다 --pos adjective --policy exploratory
```

Rust와 WASM에서 정책을 따로 선택할 수 있으며, Contextual을 함께 빌드하면 복구
입력에 선택적으로 Syntax·Frame Precision을 적용할 수 있습니다.
CLI의 `--diagnostics`와 Rust·WASM 복구 API는 복구 완료, 미지원과 검증 한도를 구분합니다.
[복구 검색 사양](specs/matching.md#실험용-비표준-입력-복구) ·
[빌드 프로필](specs/distribution.md)

## 에이전트 자동화

자동화에서는 각 형태 atom의 품사를 지정하고 `--broad --json`을 사용합니다.
설치된 full POS 사전은 자동으로 사용합니다.

```sh
kfind --broad --json v:걷다 src docs
kfind --broad --json 'n:사용자 v:검증하다' src
```

`--broad`는 어절 내부까지 찾습니다. span 주변의 원문을 확인하고, 후보가 많으면
path와 glob을 좁히거나 기본 형태 검색을 사용합니다.

프로젝트에 코딩 에이전트용 skill과 project hook을 설치하려면 다음 명령을
사용합니다.

```sh
kfind --init
kfind --init --agent codex --agent claude-code
printf 'codex\ngemini\n' | kfind --init
```

Codex는 `.agents/skills/kfind/SKILL.md`, Claude Code는
`.claude/skills/kfind/SKILL.md`, Gemini CLI는
`.gemini/skills/kfind/SKILL.md`를 사용합니다. Hook 설정은 각각
`.codex/hooks.json`, `.claude/settings.json`, `.gemini/settings.json`에 병합합니다.
설치는 기존 설정과 다른 hook을 보존하며, kfind 관리 표식이 있는 skill에 한해
기존 파일을 갱신합니다.
`SessionStart` hook은 한국어 표제어·활용형 검색에 kfind를 사용하라는 지침을 세션
context에 추가합니다. Skill이 자동으로 선택되지 않아도 적용됩니다.

설치한 통합은 같은 대상 선택 방식으로 제거합니다.

```sh
kfind --uninstall --agent codex --agent claude-code
printf 'codex\ngemini\n' | kfind --uninstall
```

`--uninstall`은 kfind 관리 skill과 `kfind --agent-hook` handler만 제거합니다.
이미 제거된 대상은 제거가 완료된 상태로 처리합니다.

실행 전 hook은 shell tool이 명시적인 한글 검색 pattern으로 `rg`, `grep` 계열이나
`git grep`을 정규식 모드로 실행하려 하면 차단하고 kfind 사용을 안내합니다.
정확한 표기 검색의 `-F`, `--fixed-strings`와 `fgrep`은 허용합니다. 한글 경로,
glob, pattern file도 허용합니다. Project hook은 각 에이전트에서 신뢰한 뒤
동작하며, Codex에서는 `/hooks`로 검토하고 신뢰합니다.

## 데이터 리소스

CLI는 `--data-dir`, 설치 경로와 개발 경로에서 full POS lexicon, enriched 용언
metadata와 component resource를 찾습니다. component 파일은 실행 파일과 같은 릴리즈
버전, schema와 source digest를 가져야 합니다. `kfind --check-data`는 검색 없이 이
계약을 검증합니다.

사용자 사전은 `--user-lexicon`, `KFIND_USER_LEXICON`,
`$XDG_CONFIG_HOME/kfind/lexicon.toml`, `$HOME/.config/kfind/lexicon.toml` 순서로
탐색합니다.

```toml
[[predicate]]
lemma = "플러그인하다"
pos = "verb"
alternation = "Ha"

[[nominal]]
surface = "LLM"
```

## 개발 검증

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features
python3 tools/readme-guard/check_readmes.py
```

형태 품질·성능 벤치마크의 실행과 보고 계약은
[`docs/benchmarks/README.md`](docs/benchmarks/README.md)에 있습니다.
[종합 실행기](tools/morph-compare/workflows/README.md)는 외부 분석기, 검색 모드,
인덱스와 반복 질의의 비용 및 UTF-8 원문 범위를 같은 입력에서 기록합니다.

## 라이선스

독립적으로 작성한 소스 코드는 MIT License입니다. 국립국어원 사전에서 가공한
데이터는 CC BY-SA 2.0 대한민국 라이선스, mecab-ko-dic 유래 데이터는
Apache-2.0을 적용합니다. 적용 범위와 고지는 [`LICENSES.md`](LICENSES.md)에
있습니다.

네이티브 CLI에서 구조 context의 window·graph·좌표 판정에 실패한 후보가 있으면
`structural_verification_incomplete` 진단을 stderr에 표시하고 종료 코드 2를 반환합니다.
이미 찾은 결과는 유지하지만 불완전한 결과로 처리해야 합니다.
