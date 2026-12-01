# SQLite 기존 원문 연동의 관리형 검색 비교

기준 aa7b46fe, 후보 0e4ac9a4에서 같은 `managed_measure`의 4,096문서·4줄
corpus(584,113 byte)를 사용했습니다. macOS 26.6.2 arm64, Apple M1 Max,
Rust 1.97.0 및 bundled SQLite의 release profile입니다. `origin/main` 027874aa는
형태 감사 runner만 변경하며 이 검색 실행기의 소스에는 영향이 없습니다.

| 질의 | 기준 p50 / p95 ms | 후보 p50 / p95 ms | p95 증감 |
| --- | ---: | ---: | ---: |
| 희소 literal | 0.033 / 0.037 | 0.034 / 0.044 | +18.9% |
| `v:걷다` | 2.314 / 2.561 | 2.342 / 2.411 | −5.86% |
| 그룹 구 | 1.846 / 2.146 | 1.854 / 1.908 | −11.1% |
| `j:이` | 5.806 / 5.875 | 5.821 / 6.021 | +2.49% |

희소 질의의 p95 차이는 0.007 ms였고 관리형 검색은 같은 SQL과 gram 표현을
생성합니다. 이 비교의 방향이 섞인 결과는 코드 변경의 가속 근거로 사용하지
않았습니다. 원문·인덱스 구축 p50은 383.189 ms와 384.290 ms였습니다.

```console
cargo build -p kfind-sqlite --example managed_measure --release --features bundled --locked
target/release/examples/managed_measure "$dir/compare.db"
```

각 revision으로 실행기를 빌드하고 비어 있는 DB 경로를 전달했습니다. 기준·후보
순서를 바꿔 fresh process 워밍업 1회 뒤 5회 실행했습니다. process당 질의별
첫 실행을 제외한 40개 샘플에서 nearest rank를 사용했습니다. fixture SHA-256은
`94c3582bf14b5cf6f20c9b742cd25c4ef21c02cf2b5b14759f2374a995d6b13c`,
실행기 SHA-256은 기준
`ec1245d6956a56ecf6e9d722a128638b5e82600fa9b5ff3c293ea38885e2781a`,
후보 `1bb0c14ea6bab8ac2bc2e5285a0dbbcc86f4a2c8e1d265ef381fd8cae571473d`입니다.
