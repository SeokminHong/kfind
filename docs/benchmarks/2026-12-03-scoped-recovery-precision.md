# 공통 검색의 복구와 통사 검증

Node.js 26.11.1, macOS 26.6.2 arm64, Apple M1 Max에서 개별 복구의 통사 정밀도
기준선 `d2eb848c`와 공통 검색 후보 `bc83a7c83756d8a962315683fe61402c7230b9c1`를
비교했다. 기준선은 Rust 1.97.0에서 `wasm-pack build crates/kfind-wasm --target nodejs
--release -- --locked --features robust,contextual-evidence`로 빌드했다. 후보는
`scripts/build-npm-package.sh`를 사용했다. 양쪽에 전달한 동일한 compact component의
SHA-256은 `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`이다.

기준선은 `compileRobust('adj:아니다', 'exploratory', { normalization: 'canonical' })`와
`findAllSyntaxPrecision`, 후보는 `compileSearch('adj:아니다', { fuzzy: true, precise: true })`와
`search`를 호출했다. `답이 아니라면 고친다. 🙂 답이 아니다면 고친다.\n`를 128회 반복한
8,576바이트를 사용했다. 입력 SHA-256은 `331e5ffbbee5eefc9dd934c29aed8b3bade533533bb64fd460c3c3ad1ee26d78`이다.
새 프로세스 1회 예열 후 교대로 5회 실행했다. 각 프로세스에서는 검색 1회 예열 후
12회 측정해 최근접 순위 p95를 계산했다. `performance.now()`와 `/usr/bin/time -l -p`를
사용했다.

| 항목 | 기준선 중앙값 [최소, 최대] | 후보 중앙값 [최소, 최대] |
| --- | ---: | ---: |
| 컴파일 ms | 7.953 [7.940, 8.034] | 8.081 [7.974, 8.323] |
| 재사용 검색 p95 ms | 11.263 [11.150, 11.416] | 12.366 [12.269, 12.423] |
| 최대 RSS MiB | 238.484 [236.813, 240.578] | 248.625 [242.281, 250.000] |

두 호출의 256개 UTF-16 반환 범위를 모두 대조했다. 결과 범위 배열 SHA-256은
`be22190c872c97c3e2e18d52984a035626ecb32f081e5c051bed423ad0f83e10`이다. 새 공통
검색은 원문 조각과 atom 위치, 출처도 함께 직렬화한다. 측정한 p95는 9.79% 늘고
최대 RSS 중앙값은 10.14 MiB 늘었다. Core 패키지의 번들러용 WASM은 2,890,642바이트에서
3,086,626바이트로 195,984바이트 늘었다. 문형 파일과 별도 사전 파일은 패키지의 표준
초기화 중 추가로 적재하지 않는다.

같은 사례를 Rust와 설치한 npm 패키지에서 주석 안의 강조 구분자로 나눠 원문 조각과
복구 표시를 확인했다. Chrome에서 번들러 빌드의 같은 결과를 확인했다. 복합 질의
정밀 검색에는 미지원 상태가 전달되며 npm CLI에서는 종료 코드 2로 보고한다.
