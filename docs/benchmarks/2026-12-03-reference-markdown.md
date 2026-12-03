# 참조 링크 Markdown의 배치 메모리

기준은 `949db9f952bda23582406fcc1c1365c9cc0ca468`이고 후보는
`1d1fd2680947ca71a6cccfb0b5d6a2e136b80404`입니다. Apple M1 Max, macOS
26.6.2, Rust 1.97.0 release, Node.js 26.11.1에서 동일한
[Full POS·성분·보강 용언 자원](2026-12-03-default-resource-profile.md)을 사용했습니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-reference-markdown -- \
  node docs/benchmarks/assets/2026-12-03-reference-markdown/measure.mjs \
  BASELINE/target/release/kfind target/release/kfind DATA_DIR
```

스크립트가 원문과 SHA-256, 양쪽의 전체 JSONL 해시를 기록합니다. 3개 입력의
상세 출력과 아래 반환 줄 수가 같았습니다. 새 프로세스와 `/usr/bin/time -l`을
사용해 1회 워밍업 후 순서를 바꿔 5회 측정했습니다. 경과 시간과 최대 RSS 중앙값입니다.

| 입력 | 반환 줄 | 시간 ms 기준 → 후보 | RSS MiB 기준 → 후보 |
| --- | ---: | ---: | ---: |
| 밀집 참조 링크, 15,930,017바이트 | 295,000 | 1970.18 → 1925.10 | 649.28 → 88.23 |
| 희소 참조 링크, 15,501,367바이트 | 25 | 229.33 → 230.77 | 145.86 → 85.66 |
| 각주·인라인 링크 혼합, 91,897바이트 | 1,700 | 61.51 → 60.70 | 66.66 → 66.59 |

밀집의 최대 RSS는 86.4%, 희소는 41.3% 감소했습니다. 각주나 문서 곳곳의
복합 정의처럼 분할 조건을 확인할 수 없는 문서는 전체 파서로 처리합니다.

## 메모리 구성

[임시 계측 패치](assets/2026-12-03-reference-markdown/capacity-counters.patch)를
기준 revision의 별도 worktree에 적용해 같은 명사·용언 구를 `--count`로
검색했습니다. 참조 Markdown은 위 밀집 입력이며, 연속 주석은
[좌표 지도 배치 측정](2026-12-03-comment-allocation.md)의 15,120,000바이트 입력입니다.

| 기준 실행의 관측량 | 참조 Markdown | 연속 주석 |
| --- | ---: | ---: |
| 디코딩 원문의 최대 Vec capacity | 27 MiB | 27 MiB |
| 논리 텍스트의 최대 String capacity | 18 MiB | 25 MiB |
| 좌표 매핑의 최대 Vec capacity | 80 MiB | 20 MiB |
| 주석 본문·줄 경계 수집 배열의 capacity | 해당 없음 | 16 MiB |
| 최대 파서 영역의 생성 직전·직후 RSS 차이 | 270.3 MiB | 160 KiB |
| 형태 후보 pending 및 group 배열의 capacity | 512 B | 512 B |
| 구 결합 group 및 history 배열의 capacity | 288 B | 288 B |

파서 수치는 `ps`로 같은 프로세스의 생성 직전·직후에 채집한 RSS 차이입니다.
할당기 상주량, 참조 확장, 후보 내부 가변 데이터, 형식화 출력의 크기는 이
capacity 표에 포함하지 않습니다. 최대값은 같은 시점의 합계로 해석할 수 없습니다.
