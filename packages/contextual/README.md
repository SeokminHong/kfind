# kfind 문맥 검색

이 패키지는 기본 형태 검색과 통사 증거 검색을 한 WASM 엔진에서
제공합니다. Node.js 20 이상 또는 WASM을 지원하는 브라우저 번들러에서
사용할 수 있습니다.

CI의 `contextual-npm` artifact에서 tarball을 받아
`npm install /path/to/kfind-contextual-1.1.0.tgz`로 설치할 수 있습니다.

```js
import { Kfind } from "@kfind/contextual";

const engine = new Kfind();
try {
  const matcher = engine.compile("걷다");
  try {
    console.log(matcher.findAll("아이들이 걸었다."));
  } finally {
    matcher.free();
  }
} finally {
  engine.free();
}
```

통사 증거가 필요하면 같은 버전의 Compact Component 파일을 읽어
`Kfind.withResources({ component })`로 초기화한 후
`compileContextual(query).findAllWithSyntax(text)`를 호출합니다.
상세 통사 증거에 정밀 판정을 적용하려면 `findAllWithSyntax(text, true)`를
사용합니다. 기본 결과와 출처는 `findAllSyntaxPrecision(text)`으로,
범위와 판정 상태는 `findAllSyntaxSummary(text, true)`로 조회합니다.
용언 문형을 사용하려면 별도 `krdict.kfpf`의 bytes로 이 패키지의
`PredicateFrameResource`를 생성하고 `findAll(text, frames)`에 전달합니다.
세 번째 인자를 `true`로 전달하면 선택적 정밀 판정을 적용합니다.
정밀 검색에 기본 결과와 출처만 필요하면 `findAllPrecision(text, frames)`을,
범위와 판정 상태가 필요하면 `findAllSummary(text, frames, true)`를 사용합니다.
파일의 `MANIFEST.json`과 `NOTICE.md`는 원천, 호환 형식과 라이선스를 설명합니다.

Core도 설치한다면 같은 버전의 `@kfind/kfind/assets`에서 compact component,
full POS, 보강 용언 자원의 URL을 가져와 한 번 읽은 원본 bytes를 두 엔진에
전달할 수 있습니다. Contextual을 단독 설치한 환경에서는 배포 자원의 경로를
직접 지정합니다. 각 WASM 인스턴스는 자체 메모리를 사용하며 엔진, 매처,
문형 객체는 생성한 인스턴스에 속합니다. 사용이 끝난 객체에는 `free()`를
호출합니다.
