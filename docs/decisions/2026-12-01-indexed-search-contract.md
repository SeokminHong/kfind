# 인덱스 후보 조회 계약

## 조회와 검증

검색 단위는 matcher에 한 번에 넘기는 원문 byte slice다. 일반 문서에서는 field 하나의
전체 원문을 사용한다. 후보 인덱스에는 원문 문자열 특징을 저장하며 표제어, 품사,
형태 분석 결과는 저장하지 않는다. 원문과 동일한 snapshot의 모든 일치 단위를
후보로 돌려주는 것이 조회 백엔드의 계약이다. 최종 span, atom span, route와 provenance는
동일한 질의·옵션·리소스의 matcher에서 얻는다. 독립된 field는 각각 검증한다.

후보 필요조건에는 전체, 공집합, 원문 고정 byte열 포함, 교집합과 합집합을 사용한다.
백엔드가 사용할 수 없는 조건은 그 조건을 만족할 가능성이 있는 모든 단위를 포함하도록
완화한다. 조회 제한, 페이지 누락, 원문 ID 누락과 snapshot 불일치로 완전성을 확인할 수
없으면 일관된 원문 전체를 읽거나 오류를 반환한다. 결과 제한은 형태 검증 뒤 적용한다.

구조 검증 불완전 진단은 실제 검증한 원문과 실행한 경로에 대해 집계한다. 후보를
제외해 실행하지 않은 경로의 진단은 관찰할 수 없다. 전체 스캔과 동일한 범위의 진단이
필요하면 전체 원문에 동일한 검증을 실행한다. 조회 중단·누락으로 인한 불완전 상태는
구조 검증 진단과 별개로 취급한다.

## Matcher 경로와 필요조건

| 실행 경로 | 후보 필요조건 |
| --- | --- |
| `AnchorEngine`에 등록된 일반 program | 실제 등록된 원문 byte anchor 포함 |
| 불규칙형, 이형태, 파생·축약형 | 활성 program의 anchor 합집합 |
| component resource 의존 program | `unique_anchors`에서 등록한 활성 경로만 사용. 필수 resource 누락은 matcher 초기화 오류 |
| `FusedCopulaEnding` | 그 atom에 대해 전체. `FusedCopulaHits`는 원문 token과 종성·어미를 검사하며 program의 `anchor`가 원문에 있어야 할 이유가 없음 |
| `Nfc`, `None`, `Canonical` | 각각 실제 anchor bytes 사용. `Canonical`의 일반 경로는 NFC·NFD branch의 합집합 |
| 유효한 검색 경로가 없는 atom | 공집합 |

`unique_anchors`가 만든 anchor와 실행 program 연결을 조회 계획 생성의 입력으로 사용한다.
소비 범위 확장과 국소 구조 판정은 anchor hit 이후에 실행되므로 등록된 고정 byte열은
여전히 필요하다. 융합 지정사는 합성 anchor ID의 실행 유형으로 처리한다.

순차 질의는 각 atom 필요조건의 교집합, disjunction은 합집합을 사용한다. 그룹 질의는
`QueryGraph`의 시작·선행·종료 경로에서 필요조건을 계산하고 공통 경로를 공유한다.
원문의 순서, 간격, 줄 경계와 주변 token 제약은 원문 전체에 대한 matcher 검증에서 적용한다.

## 공개 경계

Rust 파사드는 I/O와 별개인 후보 필요조건을 노출한다. 내부 `QueryPlan`과 program은
expert 계약에 남는다. JavaScript에는 같은 의미를 담는 공개 표현을 제공하며 검증
offset은 기존 UTF-16 계약을 따른다. SQLite 연결, 인덱스 저장 방식, 호출 순서와
비동기 런타임은 백엔드 또는 호출자가 소유한다.

SQLite 방식은 같은 matcher, 원문과 질의에서 직접 스캔, SQL 함수, FTS5 trigram,
인코딩 gram FTS5, posting 테이블과 혼합 방식을 비교한 뒤 선택한다. FTS5 trigram의
`MATCH`는 3 scalar 미만의 문자열을 회수하지 못한다. 그 조건은 짧은 gram 조회 또는
원문 전체로 완화한다. SQL 함수의 auxdata는 SQLite가 폐기할 수 있어 cache miss에서
다시 컴파일할 수 있어야 한다.

- [SQLite FTS5](https://sqlite.org/fts5.html#the_trigram_tokenizer)
- [SQLite 함수 auxdata](https://sqlite.org/c3ref/get_auxdata.html)
