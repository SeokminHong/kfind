# 1.1.0 검색 계약 대조

네이티브 기준은 `v1.1.0`의 `f849491af84d9fc0eb1d9ea4fc5d7dffa9f48c32`이며
후보는 `c3401169065d6df4d65c3fe0820fb1eef8e0b05f`다. 양쪽을 같은 macOS Apple
Silicon 환경에서 Rust 1.97로 `cargo build --release --locked -p kfind-cli --bin kfind`를
실행해 비교했다. JavaScript의 기준은 npm에서 설치한 `@kfind/kfind@1.1.0`이며
후보 WASM은 `ca7db691579d605dca42c3223d43b9bca8c5488a`에서 빌드한 Core이다.
이 대조는 제품 버전을 올리기 전 동일 버전 헤더의 자원을 확인했다.

## 기존 호출

네이티브 임베디드 검색에서 `v:걷다`, `adj:덥다`, `n:요리`, `lit:걸었다`,
`v:걷다 | v:가다`, `n:일 v:하다`와 일치 없는 명사 질의를 실행했다. 일반
출력, JSON Lines, 줄·열 위치의 21회 호출에서 stdout과 종료 코드가 같았다.
알 수 없는 옵션과 잘못된 확장 값은 양쪽 모두 종료 코드 2였다.

따옴표 없는 `(`와 `()`는 1.1.0의 문자열 검색과 달리 후보에서 종료 코드
2와 질의 오류를 반환했다. 전역 `--literal`도 그룹 문법을 해석한다.
`lit:"("`을 쓰면 두 버전 모두 같은 원문을 찾았다.

Node 26.11.1에서 v1 npm이 포함한 compact component와 보강 용언 TSV를 후보
Core에서 읽었다. 같은 버전 헤더를 가진 이전 KFC와 TSV 모두 로드됐다.
활용·구성 요소·구·NFD 입력·literal의 5개 질의에서 기본 `findAll`의 전체
범위와 출처가 일치했다. 공개 1.1.0 npm에는 `fullPosFileUrl`, `findAt`,
`findAllWithDiagnostics`, `candidatePlan`이 없다. SQLite 연결에서 SQL 함수와
원문 인덱스의 rollback, 원문 범위, 무결성 및 제한을 검증하는 11개 테스트를
통과했다.

## 오류와 정책 조합

후보 Core는 KFC 누락이 필요한 Smart 컴파일에서 오류를 냈다. 잘린 KFC와
payload를 바꾼 KFC를 거절했고, 기존에 로드한 자원은 유지했다. `findAt`은
surrogate pair 중간 위치를 거절하고 범위 밖에서는 `null`을 반환했다.
알 수 없는 compile 옵션, 해제된 엔진·매처와 0건 상한을 초과하는 입력은
오류를 반환했다. Contextual npm 소비자 검사에서는 문형 누락, 잘못된
KFPF 형식과 원천 체크섬, 다른 인스턴스의 문형과 해제된 객체를 거절했다.

후보의 통합 WASM에서는 기본, Derivation, Literal, literal 태그, Token, Any,
구, 단일 atom 대안, 정규화 None, NFD Canonical의 열 가지 조합을 확인했다.
Off와 Conservative 범위는 Core와 일치했다. Syntax와 Frame의 기본·요약·상세
범위와 Robust 기본·상세 범위도 성공 조합에서 일치했다. Token·Any와 구의
정밀 요청은 단일 Smart atom 오류를 반환했다. Legacy API는 literal과
정규화 None을 기존 복구 없는 형태 검색으로 처리했다. 단일 Smart atom으로
컴파일된 대안에서는 Syntax·Frame 및 복구가 동작했다.

2.0 버전 헤더에서 이전 KFC를 거절하는 조건과 최종 RC 소비자는 패키지
버전을 올린 뒤 확인한다.
