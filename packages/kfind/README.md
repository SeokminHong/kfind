# @kfind/kfind

WebAssembly로 실행되는 JavaScript·TypeScript용 한국어 표제어 검색
패키지입니다.

2.0 소스 빌드는 저장소의 [설치 안내](https://kfind.pages.dev/guide/installation#npm-installation)를
따라 패키지 tarball을 만든 뒤 설치합니다.

Node.js와 브라우저의 `createKfind()`는 검색 자료를 읽기 전에 엔진을 반환합니다.
`await engine.search()`와 `await engine.compile()`은 질의에 필요한 자료를 자동으로
준비합니다. Literal 검색은 검색 자료를 읽지 않습니다. 같은 엔진에서 여러 질의가
필요로 하는 자료는 한 번 읽고 검증합니다. 준비한 매처는 동기로 검색합니다.

```js
import { createKfind } from "@kfind/kfind";

const engine = await createKfind();
try {
  const text = "길을 걸어 갔다.";
  const result = await engine.search(text, "걷다");
  for (const match of result.matches) {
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
const matcher = await engine.compile("v:걷다|n:사용자|n:검증");
```

대안에 공백 구를 넣거나 괄호로 묶을 수 있습니다. `engine.compile("(사과 | 배) 가격")`은 두 경로를 한 번의 검색으로 처리합니다. Literal 연산자는 escape하거나 인용합니다.

`compile`은 `mode`(`smart`, `exact`, `broad`, `literal`), `derived`, `maxGap`,
`fuzzy`, `precise`를 받습니다. `search`에서는 입력 범위와 결과 제한도 지정할 수 있습니다.
반복 검색을 끝내면 `matcher.free()`를 호출합니다.

표기 복구 `fuzzy: true`는 Smart·Exact, 정밀 검증 `precise: true`는 Smart·Exact·Broad에
적용합니다. 지원 범위가 겹치는 질의에서는 두 옵션을 함께 쓸 수 있습니다. Literal에서
형태 옵션을 요청하거나 Broad에서 Fuzzy를 요청하면 컴파일 오류를 반환합니다.
복구한 결과의 `recovered`는 `true`입니다. `details: true`는 형태 출처, 원문의 복구 편집과
정밀 검증에서 관찰한 해석을 반환합니다.
괄호 대안의 match에는 선택된 원본 쿼리 atom 번호가 `queryAtomIndices`에 들어갑니다.

`matcher.search(source, { scope: "text" })`는 Markdown 표시 텍스트를 검색하고
원문의 UTF-16 좌표를 반환합니다. `scope: "comments"`는 주석을 검색하며 `extension`으로
확장자를 지정할 수 있습니다. 불연속 범위는 `fragments` 및 atom의 `coreFragments`,
`tokenFragments`에 들어갑니다. `progress.enumeration`은 열거가 끝났는지, 제한에
닿았는지 또는 콜백에서 중단했는지 표시합니다. `progress.verification`은 지금까지 적용한
검증의 상태입니다.

일치 좌표는 UTF-16 코드 단위이며 `String.prototype.slice`에 바로 사용할 수 있습니다.
직접 리소스를 조립하거나 개별 분석을 조사하는 바인딩은 `@kfind/kfind/expert`에서 제공합니다.

패키지는 Node.js 20 이상에서 `kfind` 실행 파일도 제공합니다.

```sh
npm exec -- kfind 걷다 README.md
npm exec -- kfind --exact --json v:걷다 src
npm exec -- kfind 'v:걷다|n:사용자' src
```

경로가 없으면 TTY에서는 현재 디렉터리를, pipe에서는 표준 입력을 검색합니다.
`--exact`, `--broad`, `--derived`, `--max-gap`,
`--literal`, `--fuzzy`, `--precise`, `--text`, `--comments`, `--raw`, `--json`을 사용할 수
있습니다. npm CLI는 파일을 재귀 순회하고 검색 정책에 필요한 패키지 리소스를 사용합니다.
파일과 stdin에 `--encoding auto|utf-8|utf-16le|utf-16be|cp949`를 지정할 수 있으며,
`euc-kr`와 `windows-949`는 `cp949`의 별칭입니다. 기본 `auto`는 BOM과 첫 비 ASCII 문자를
판별하고 UTF-8을 우선합니다. 긴 ASCII 접두부 뒤의 CP949 한글도 판별합니다.
첫 두 바이트가 UTF-8 문자와 CP949 한글 양쪽에 유효하면 최대 8 KiB 접두부로 판별합니다.
모호한 레거시 문장 부호로 시작하는 파일은 인코딩을 명시합니다. 잘못된 바이트는 입력 오류입니다.
JSON의 `inputEncoding`은 선택한 입력 인코딩이며 `offsetUnit`은 `utf16-code-units`입니다.
범위는 BOM을 제외하고 CRLF를 보존한 디코딩된 원문을 기준으로 합니다. 출력은 UTF-8입니다.
형태 검색은 같은 한글의 NFC와 NFD 표기를 함께 찾습니다.

`--literal`은 공백과 기호를 포함한 질의 인수 전체를 원문 부분 문자열로 찾습니다.
JavaScript에서는 `await engine.compile(text, { mode: "literal" })`로 같은 검색을 준비합니다.

패키지는 다음 asset을 export합니다.

- `@kfind/kfind/assets`
- `@kfind/kfind/assets/full-pos.bin`
- `@kfind/kfind/assets/predicates.enriched.tsv`
- `@kfind/kfind/assets/morphology-component-compact.kfc`

## Asset 자체 서빙

형태 구성 요소 리소스는 `smart`가 원문 어절 내부의 같은 품사 성분 범위와 인접 어절의
구조를 검증할 때 사용하는 약 35.6 MiB의 색인입니다. Full POS 사전은 질의에 적용할 수 있는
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

각 패키지 버전의 component resource header에는 같은 버전이 들어 있습니다. 다른
버전의 리소스를 읽으면 초기화 오류가 발생합니다. npm `prepack`은 게시 전에 WASM과
리소스를 다시 만들고 검증합니다. 애플리케이션은 배포한 패키지와 리소스의 버전을 함께 갱신합니다.

코드와 배포 asset의 라이선스는 `LICENSES.md`에 정리되어 있습니다. 패키지는
browser bundler와 Node.js ESM 환경에서 사용합니다.
