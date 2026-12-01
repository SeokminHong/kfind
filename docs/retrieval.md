# 외부 인덱스를 이용한 형태 검색

kfind는 질의를 분석해 활용형과 형태별 검색 경로를 준비합니다. 인덱스에는
원문 문자열이나 gram을 저장할 수 있습니다. 원문을 입력할 때 표제어를 추출하거나
품사를 태깅할 필요가 없습니다. 인덱스 문자열 포맷이 같으면 형태 사전과 규칙을
바꿔도 인덱스를 재구축할 필요가 없습니다.

## 검색창의 기본 설정

검색창에서 받은 `사용자`, `권한 확인하다`, `API 요청`은 품사를 지정하지 않고
컴파일합니다. 기본 설정은 Smart 경계, Inflection 확장, NFC입니다. 사전에 등재된
기본형과 그 활용을 검색하며, 입력을 임의의 활용형에서 표제어로 역분석하거나
동의어로 확장하지 않습니다. 명시적 품사와 Any를 사용하는 에이전트 자동화 설정은
별도로 선택합니다.

- Embedded core는 항상 포함되며 기본 어휘의 자동 품사 분석에 사용됩니다.
- Full POS는 기본 어휘 밖의 등재어와 품사 후보를 추가합니다. Enriched predicate는
  활용에 필요한 용언 메타데이터를 추가합니다.
- Component는 Smart 경계의 형태 결합과 구조 판정에 쓰입니다. 필요한 component가
  없으면 컴파일 오류를 반환합니다.
- 사용자 사전은 CLI의 `--user-lexicon`이나 Rust expert의 호출자 구성 `Lexicons`에서
  선택적으로 사용합니다. JavaScript의 공개 `withResources`에는 사용자 사전 필드가
  없습니다.

리소스는 배포한 kfind 버전에 맞추고 프로세스마다 초기화한 Engine을 재사용합니다.
Node.js와 브라우저는 `@kfind/kfind/assets`의 `fullPosFileUrl`,
`enrichedPredicatesFileUrl`, `componentResourceFileUrl`을 사용합니다.
Full POS를 포함한 npm 빌드에서는 세 asset을 같은 패키지에서 얻습니다.
브라우저에서는 bundler가 출력한 URL을 호출자가 명시적으로 요청합니다.
설치 용량과 초기화 비용은 [Untagged Smart 측정](benchmarks/2026-12-01-untagged-smart-retrieval.md)에
정리되어 있습니다.

## 후보 조회 계약

Rust의 `matcher.candidate_plan()`과 JavaScript의 `matcher.candidatePlan()`은
같은 의미의 조건 그래프를 제공합니다. 노드를 번호 순서대로 처리하면 각
`And`와 `Or`의 자식은 이미 처리한 노드입니다. 마지막에 root를 읽습니다.

| 조건 | 조회 의미 |
| --- | --- |
| All | 검색 대상 field 전체 |
| None | 빈 후보 집합 |
| Contains | 원문에 해당 UTF-8 byte열을 포함하는 field |
| And | 자식 조건의 교집합 |
| Or | 자식 조건의 합집합 |

백엔드는 각 조건의 의미를 만족하는 원문을 모두 회수해야 합니다. 더 많은 후보를
반환해도 됩니다. 정확한 고정 substring을 지원하면 직접 조회할 수 있습니다.
원문에서 추출한 gram 인덱스는 앵커에 포함된 gram 일부를 필요조건으로 사용할
수 있습니다. Query와 인덱싱에서 같은 인코딩을 사용합니다.

인덱스가 3-scalar gram만 제공하면 1–2 scalar 앵커는 전체로 완화해야 합니다.
공백·문장부호를 제거하는 tokenizer나 token prefix 검색은 임의의 원문 substring을
모두 회수할 수 있는 조건에서만 사용할 수 있습니다. Unicode 정규화, 대소문자 변환,
분석기 및 column 범위도 해당 조건의 완전성을 확인하는 데 포함됩니다. Canonical
모드의 일반 앵커는 NFC와 NFD를 각각 포함합니다. 호출자가 원문을 정규화해 matcher에
넘기면 일치 조건과 span이 달라질 수 있습니다.

지원하지 않는 자식은 전체로 완화합니다. 교집합에서는 나머지 조건을 적용할 수
있으며, 합집합에서는 전체로 전파됩니다. 백엔드가 OR를 실행하지 못하면 각각
조회해 호출자 쪽에서 ID를 합치거나 전체를 읽습니다. 쿼리 한도, 중단, 다음 페이지
실패 등으로 이 범위를 확보할 수 없으면 명시적으로 오류 또는 불완전을 반환합니다.

## 원문과 결과

한 field를 하나의 검색 단위로 취급하고 인덱스와 원문 저장소 사이에서 문서 ID·field
ID·revision을 연결합니다. 별개의 field를 이어 붙이면 원문에 없던 구가 일치할 수
있습니다. 후보를 검증할 때는 동일한 snapshot에 속하는 전체 field를 같은 matcher에
전달합니다. 청크 단위 조회는 앵커, 구 경계, 구조 문맥과 원문 좌표를 모두 보존할
수 있을 때 적용합니다.

원문이 인덱스보다 최신이면 후보에서 문서가 빠질 수 있습니다. 알려진 누락·변경분도
같은 snapshot에서 함께 스캔하거나, 인덱스가 반영한 snapshot을 검색하거나, 원문을
전체 스캔합니다. 조회한 ID의 revision 확인만으로 인덱스에 없는 새 ID를 검출할 수
없으므로 대상 범위의 인덱싱 완료 여부도 확인해야 합니다.

최종 결과는 기존 matcher의 원문 span과 provenance를 사용합니다. 구조 검증 불완전
진단은 실제 검증한 문서에 해당합니다. 조회의 완전성을 관찰할 때는 인덱스 동기화,
페이지 소진, 원문 누락 및 취소 여부를 따로 확인합니다.

후보는 문서 ID와 field ID로 중복을 제거합니다. 결과 수 제한은 형태 검증을 통과한
항목에 적용합니다. 후보 순위를 최종 순위로 쓸 수 있는 기준이 없다면 검증 후
정렬합니다. 동일 순위에서는 고유 ID를 tie-breaker로 쓰고 같은 snapshot에서 cursor를
재사용합니다.

## Rust

```rust
use kfind::{CompileOptions, Engine, ResourceBundle, SearchDiagnostics};

let engine = Engine::with_resources(ResourceBundle {
    full_pos: Some(&full_pos_bytes),
    enriched_predicates: Some(&enriched_predicate_tsv),
    component: Some(component_bytes),
})?;
let matcher = engine.compile("권한 확인하다", &CompileOptions::default())?;
let plan = matcher.candidate_plan();
let diagnostics = SearchDiagnostics::default();

// retrieve와 load는 caller가 정의하며 같은 snapshot을 공유합니다.
for id in index.retrieve(&plan, snapshot)? {
    let original = documents.load(id, snapshot)?;
    let hits = matcher.find_all_with_routes_with_diagnostics(&original, &diagnostics);
    if !hits.is_empty() {
        results.push((id, hits));
    }
}
let incomplete = diagnostics.structural_verification_incomplete();
```

`CandidatePlan::accepts`는 원문 bytes에서 조건을 평가하는 메모리 참조 구현입니다.
새 백엔드도 직접 matcher와 결과 문서, span, route, provenance가 일치하는지
대조할 수 있습니다. 짧은 앵커, NFD, 구와 활성 융합 지정사를 함께 검증합니다.

## JavaScript와 TypeScript

```ts
import { Kfind, type CandidatePlan } from "@kfind/kfind";

// Prepare these assets when the service starts and reuse the engine across requests.
const engine = Kfind.withResources({ fullPos, enrichedPredicates, component });
try {
  const matcher = engine.compile("권한 확인하다");
  try {
    const plan: CandidatePlan = matcher.candidatePlan();
    for await (const id of index.retrieve(plan, scope, snapshot)) {
      const document = await documents.load(id, scope, snapshot);
      const result = matcher.findAllWithDiagnostics(document.body);
      structuralVerificationIncomplete ||= result.structuralVerificationIncomplete;
      if (result.matches.length > 0) results.push({ id, matches: result.matches });
    }
  } finally {
    matcher.free();
  }
} finally {
  engine.free();
}
```

검색 계획의 `version`은 현재 1입니다. `contains.text`는 UTF-8로 인코딩할
앵커이고 결과 span은 JavaScript 원문의 UTF-16 기준입니다. Byte 인덱스를 쓸 때는
`TextEncoder`와 같이 원문·앵커에 동일한 인코더를 적용합니다.

- [SQLite 사용 가이드](sqlite.md)
- [외부 어댑터 검증 도구 및 실행 예제](../tools/retrieval-prototype/README.md)
- [PostgreSQL 후보 조회 실험 재현](../tools/retrieval-prototype/README.md)
