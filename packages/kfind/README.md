# @kfind/kfind

WebAssembly로 실행되는 JavaScript·TypeScript용 한국어 표제어 검색
패키지입니다.

```sh
npm install @kfind/kfind@1.1.0
```

`createKfind()`는 확장 용언을 준비합니다. Full POS 사전, 성분 자료와 용언 문형은 각각
처음 사용하는 질의에서 검증합니다. Node.js는 검증할 때 해당 자료를 읽고, 브라우저는
동기 컴파일에 사용할 바이너리를 엔진 초기화에서 받아 둡니다.
엔진을 재사용해 바로 검색하거나 같은 질의를 여러 원문에 실행합니다.

```js
import { createKfind } from "@kfind/kfind";

const engine = await createKfind();
try {
  const text = "길을 걸어 갔다.";
  for (const match of engine.search(text, "걷다").matches) {
    console.log(text.slice(match.start, match.end));
  }
} finally {
  engine.free();
}
```

`matcher.searchFirst(text)`는 첫 일치까지 검색합니다. `matcher.visitMatches(text, emit)`는
일치를 순서대로 전달하며 콜백이 `false`를 반환하면 멈춥니다. 모든 메서드가 준비한 복구와
정밀 검증 정책을 적용합니다.

여러 atom 중 하나를 찾으려면 `|`를 사용합니다.

```js
const matcher = engine.compile("v:걷다|n:사용자|n:검증");
```

대안에 공백 구를 넣거나 괄호로 묶을 수 있습니다. `engine.compile("(사과 | 배) 가격")`은 두 경로를 한 번의 검색으로 처리합니다. Literal 연산자는 escape하거나 인용합니다.

`compile`은 `mode`(`smart`, `exact`, `broad`, `literal`), `derived`와 `maxGap`을
받습니다. `search`에서는 여기에 입력 범위와 결과 제한도 함께 지정할 수 있습니다.
반복 검색을 끝내면 `matcher.free()`를 호출합니다.

단일 Smart 질의에는 입력 복구 `fuzzy: true`와 통사 정밀도 `precise: true`를 함께
지정할 수 있습니다. 복구한 결과의 `recovered`는 `true`입니다. 입력 범위와 검증 상태는
공통 `search` 결과에서 확인합니다.
괄호 대안의 match에는 선택된 원본 쿼리 atom 번호가 `queryAtomIndices`에 들어갑니다.

`matcher.search(source, { scope: "text" })`는 Markdown 표시 텍스트를 검색하고
원문의 UTF-16 좌표를 반환합니다. `scope: "comments"`는 주석을 검색하며 `extension`으로
확장자를 지정할 수 있습니다. 불연속 범위는 `fragments` 및 atom의 `coreFragments`,
`tokenFragments`에 들어갑니다. `progress.enumeration`은 열거가 끝났는지, 제한에
닿았는지 또는 콜백에서 중단했는지 표시합니다. `progress.verification`은 지금까지 적용한
검증의 상태입니다.

Match offset은 UTF-16 code unit 기준이므로 `String.prototype.slice`에 직접
사용할 수 있습니다. CLI의 사전 profile이 필요하면
`Kfind.withResources({ fullPos?, enrichedPredicates?, component?, predicateFrames? })`에 resource
bytes를 전달합니다.

패키지는 Node.js 20 이상에서 `kfind` 실행 파일도 제공합니다.

```sh
npx @kfind/kfind 걷다 README.md
pnpm dlx @kfind/kfind 걷다 README.md
yarn dlx @kfind/kfind 걷다 README.md
npx @kfind/kfind --exact --json v:걷다 src
npx @kfind/kfind 'v:걷다|n:사용자' src
```

`yarn dlx`는 Yarn 2 이상에서 사용할 수 있습니다. 세 일회 실행 명령은 모두
패키지의 `kfind` bin을 실행합니다.

경로가 없으면 TTY에서는 현재 디렉터리를, pipe에서는 표준 입력을 검색합니다.
`--exact`, `--broad`, `--derived`, `--max-gap`,
`--literal`, `--fuzzy`, `--precise`, `--text`, `--comments`, `--raw`, `--json`을 사용할 수 있습니다. npm CLI는 UTF-8 파일을 재귀
순회하며 full POS가 필요한 검색은 native CLI를 사용해야 합니다.
형태 검색은 같은 한글의 NFC와 NFD 표기를 함께 찾습니다.

`--literal`은 공백과 기호를 포함한 질의 인수 전체를 원문 부분 문자열로 찾습니다.
JavaScript에서는 `engine.compile(text, { mode: "literal" })`로 같은 검색을 준비합니다.

패키지는 다음 asset을 export합니다.

- `@kfind/kfind/assets`
- `@kfind/kfind/assets/full-pos.bin`
- `@kfind/kfind/assets/predicates.enriched.tsv`
- `@kfind/kfind/assets/morphology-component-compact.kfc`

## Asset 자체 서빙

형태 구성 요소 리소스는 `smart`가 원문 어절 내부의 같은 품사 성분 범위와 인접 어절의
구조를 검증할 때 사용하는 35.4 MiB 색인입니다. Full POS 사전은 질의에 적용할 수 있는
표제어와 품사 분석을 제공하고, 보강 용언 TSV는 확인된 어간 교체와 파생 정보를 제공합니다.

### Browser SPA

Vite처럼 `new URL(relative, import.meta.url)`을 처리하는 browser bundler는
resolver export를 import하면 같은 package 버전의 asset을 content hash가 붙은 정적
파일로 출력합니다. SPA는 bundler가 만든 same-origin URL을 fetch해 resource bytes를
초기화할 수 있습니다.

```js
import { Kfind } from "@kfind/kfind/expert";
import { componentResourceFileUrl } from "@kfind/kfind/assets";

const response = await fetch(componentResourceFileUrl);
if (!response.ok) {
  throw new Error(`component resource: ${response.status}`);
}

const engine = Kfind.withResources({
  component: new Uint8Array(await response.arrayBuffer()),
});
```

### Node.js 서버

Node.js에서는 같은 export가 설치 package 내부의 `file:` URL을 반환합니다. 서버는
이 URL로 같은 버전의 asset을 직접 정적 서빙할 수 있습니다.

```js
import { createReadStream } from "node:fs";
import { createServer } from "node:http";
import { componentResourceFileUrl } from "@kfind/kfind/assets";

createServer((request, response) => {
  if (request.url !== "/morphology-component-compact.kfc") {
    response.writeHead(404).end();
    return;
  }

  response.writeHead(200, {
    "Cache-Control": "no-cache",
    "Content-Type": "application/octet-stream",
    "X-Content-Type-Options": "nosniff",
  });
  createReadStream(componentResourceFileUrl).pipe(response);
}).listen(3000);
```

### HTTP 배포 계약

- Full POS와 KFC는 `application/octet-stream`, TSV는
  `text/tab-separated-values; charset=utf-8`로 응답하고
  `X-Content-Type-Options: nosniff`를 설정합니다.
- Content hash 또는 package version이 URL에 포함된 asset만
  `public, max-age=31536000, immutable`로 캐시합니다. 고정 URL은 `no-cache` 또는
  짧은 수명과 revalidation을 사용합니다.
- 다른 origin에서 서빙할 때는 실제 application origin을
  `Access-Control-Allow-Origin`에 명시합니다.
- Package upgrade에서는 JavaScript, WASM과 resource를 함께 배포합니다. Component
  header의 package version이 engine과 다르면 초기화를 거부합니다.

Resolver는 별도로 배포하는 세 리소스 파일의 위치를 반환합니다. 브라우저에서는 애플리케이션이
번들러가 만든 URL에서 데이터를 읽어 바인딩에 전달합니다. 기본 생성자, `Kfind.withFullPos`와
`loadComponentResource`도 사용할 수 있습니다.

각 패키지 버전의 component resource header에는 같은 버전이 들어 있습니다. 다른
버전의 리소스를 읽으면 초기화 오류가 발생합니다. npm `prepack`은 게시 전에 WASM과
리소스를 다시 만들고 검증합니다. 애플리케이션은 배포한 패키지와 리소스의 버전을 함께 갱신합니다.

코드와 배포 asset의 라이선스는 `LICENSES.md`에 정리되어 있습니다. 패키지는
browser bundler와 Node.js ESM 환경에서 사용합니다.
