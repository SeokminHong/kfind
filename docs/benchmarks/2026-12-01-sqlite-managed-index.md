# SQLite 참조 인덱스 실행 비용

기준 6cefb86fe97679d59fb3f02c33ff875c12671d6f에서 쓰는 matcher와 후보
394ff5ca857b20be3550e294d49d9bf81be3d098의 `IndexedStore`를 비교했다.
후보 binary에서 인덱스 경유와 직접 스캔을 교대로 실행했다. 같은 matcher,
트랜잭션 경계와 결과 API를 사용하며 매 실행에서 문서·span·route·provenance를
대조했다.

macOS 26.6.2 arm64, Apple M1 Max, 32 GiB, Rust·Cargo 1.97.0과 bundled SQLite
3.54.1의 release profile을 사용했다. Corpus는 [SQLite 방식 비교](2026-12-01-sqlite-retrieval.md)의
4,096문서·4줄 조합(584,113 byte)이다. 원본 fixture SHA-256은
`94c3582bf14b5cf6f20c9b742cd25c4ef21c02cf2b5b14759f2374a995d6b13c`,
runner SHA-256은
`b54a25c7307cf1405b9da34967e62e98210166d8e1be7f0cf0cbf5cde4fa9910`이다.

```console
cargo build -p kfind-sqlite --example managed_measure --release --features bundled --locked
for run in 0 1 2 3 4 5; do
  /usr/bin/time -l target/release/examples/managed_measure "$dir/$run.db" > "$dir/$run.jsonl" 2> "$dir/$run.time"
done
```

`dir`에는 새 임시 디렉터리를 지정한다. fresh process 0번은 워밍업이고 1–5번을
집계했다. 각 process의 질의별 첫 실행을 제외하고 반복 8회씩 40개 샘플의
p50·p95·p99를 nearest rank로 산출했다. 계획 생성, SQLite 조회와 원문 검증을
포함하며 query compile은 별도다.

| 질의 | 스캔 p50 / p95 / p99 ms | 인덱스 p50 / p95 / p99 ms |
| --- | ---: | ---: |
| `j:이` | 5.173 / 5.380 / 5.420 | 5.872 / 6.145 / 6.186 |
| `lit:걸었` | 1.648 / 1.699 / 1.710 | 0.247 / 0.272 / 0.308 |
| `lit:검색인수검증` | 1.983 / 2.017 / 2.068 | 0.035 / 0.053 / 0.055 |
| `v:걷다` | 3.790 / 3.959 / 3.978 | 2.340 / 2.488 / 2.897 |
| `(n:길 \| n:사과) v:걷다` | 6.775 / 7.075 / 7.102 | 1.854 / 1.975 / 1.988 |
| `이다` | 35.216 / 36.268 / 36.578 | 38.615 / 40.088 / 40.554 |

원문·인덱스 동시 구축은 380.185 ms(377.367–393.858), 외부 content의
원문을 읽는 FTS5 rebuild는 117.874 ms(117.147–123.074)였다. 프로토타입과
참조 인덱스의 구축은 서로 다른 갱신 경로다. 참조 인덱스의 트리거는 원문 갱신과
posting을 함께 적용하며 별도 일관성 검사도 제공한다.

같은 DB의 read-only 연결 4개에서 각각 `v:걷다`를 8번 실행한 배치의
중앙 처리량은 스캔 760.7 queries/s(680.4–801.0), 인덱스 412.2 queries/s
(388.3–449.3)였다. 두 배치는 같은 28,768개 일치를 반환했다. 이 질의는 단일
연결에서 인덱스를 쓸 때 더 빨랐으며, 동시 실행에서의 우위는 관찰되지 않았다.
동시 쓰기 및 여러 field를 가진 문서의 처리량은 측정 범위에 포함하지 않았다.
