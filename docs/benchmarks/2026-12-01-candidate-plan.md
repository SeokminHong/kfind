# 인덱스 후보 계획과 구 검색 비용

기준 678c1ff21dd841e71185f7c41802af2f6c0c4d28와 후보
8eae831c28d738a32113dbe92d9986789d2214b5를 macOS 26.6.2 arm64, Apple M1 Max,
32 GiB, Rust·Cargo 1.97.0, Criterion 0.7.0의 동일한 Cargo bench profile로 빌드했다.

| Workload | 기준 p95 | 후보 p95 | p95 증감 |
| --- | ---: | ---: | ---: |
| 32 경로 그룹 질의 컴파일 | 9.795 µs | 9.823 µs | +0.29% |
| 1,024행 그룹 구 matcher | 537.766 µs | 515.111 µs | −4.21% |
| canonical `v:걷다` 후보 계획 | — | 14.617 µs | — |
| 32 경로 그룹 후보 계획 | — | 6.964 µs | — |

Criterion의 기준·후보 대표 시간은 그룹 컴파일 9.566·9.594 µs, 그룹 matcher
531.87·513.93 µs였다. 기존 compile·scan에서는 후보 계획을 생성하지 않는다.
이 비교에서 기존 경로의 유의미한 느려짐은 관찰되지 않았다. matcher 수치는 실행 간
편차를 포함하며 별도의 검색 가속 효과를 나타내지 않는다. 후보 계획 비용은 이미
컴파일된 matcher 한 개를 사용하며 인덱스 조회와 원문 검증 시간은 제외했다.

질의, 합성 corpus와 검증 조건은 `crates/kfind-testkit/benches/query_matcher.rs`에
있다. 기준·후보 runner의 SHA-256은 각각
`7eb916f6f03954d18ab1aabcdb234001a6a73294a38848b1aa72f8330d5bc3ef`,
`1c73c8a4d83b722271a8659481e89c441504f2dbeb5a490dd9f6fc3d0aa8ab2d`이다.

```console
cargo bench -p kfind-testkit --bench query_matcher --locked --no-run --message-format=json
CRITERION_HOME=target/criterion/retrieval-base "$baseline" --bench '^(query_compile/grouped_32_paths|matcher/grouped_find_all)$' --noplot --warm-up-time 1 --measurement-time 2 --sample-size 30
CRITERION_HOME=target/criterion/retrieval-candidate "$candidate" --bench '^(query_compile/grouped_32_paths|matcher/grouped_find_all|candidate_plan/.*)$' --noplot --warm-up-time 1 --measurement-time 2 --sample-size 30
```

각 executable은 해당 revision의 Cargo JSON `query_matcher` artifact를 사용했다.
각 workload는 1초 warm-up 한 번 뒤 30개의 sample을 수집했다. p95는
`new/sample.json`의 각 sample을 반복 횟수로 나눈 뒤 95번째 백분위수
(정렬 후 29번째 값)를 선택했다.
