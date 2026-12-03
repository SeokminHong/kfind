# 네이티브 CLI 복구와 정밀 검색

기준선 `5102fef8f7e3560800a7d4626cceefa7c0bd7095`과 후보
`85c41ee0fa238f679028a889db46cb6f0c9fb956`을 macOS 26.6.2 arm64의 Apple M1 Max에서
비교했다. Rust 1.97.0에서 `cargo build --release --locked -p kfind-cli --features
robust,contextual-evidence --bin kfind --bin kfind-robust`를 사용했다. 두 빌드에
[조사 복구 벤치마크와 동일한 Full POS, compact component, 보강 용언 TSV](2026-12-03-particle-tail-key-recovery.md#실행-비용)를 사용했다.

원문은 `답이 아니라면 고친다.\n`을 4,096회, 복구 입력은 `답이 아니라면 고친다.\n답이 아니다면 고친다.\n`를
2,048회 반복한 각각 126,976바이트다. 원문 SHA-256은
`fc19c1b614857ea3da934eb45dade6003423decf178312cd55c8f8a3952357ef`, 복구 SHA-256은
`f160f72758e22c21994f71990b8d910f7c36bb515ffdff61ec57ad165efe9616`이다.
새 프로세스로 1회 예열하고 교대로 5회 실행했다. Node.js 26.11.1의 `performance.now()`로
명령 시간을, `/usr/bin/time -l -p`로 최대 RSS를 측정했다.

```sh
# 양쪽 기본 형태 검색
kfind --data-dir "$data" --count 'adj:아니다'
# 기준선 연구 실행기
kfind-robust --policy exploratory --syntax --normalization canonical \
  --full-pos "$data/lexicon.bin" --component "$data/morphology-component-compact.kfc" \
  --count 'adj:아니다'
# 후보 공통 명령
kfind --data-dir "$data" --count --fuzzy --precise 'adj:아니다'
```

| 경로 | 기준선 ms 중앙값 [최소, 최대] | 후보 ms 중앙값 [최소, 최대] | 기준선 RSS MiB 중앙값 [최소, 최대] | 후보 RSS MiB 중앙값 [최소, 최대] |
| --- | ---: | ---: | ---: | ---: |
| 기본 형태 검색 | 96.31 [96.14, 96.92] | 95.64 [94.68, 96.03] | 62.77 [62.63, 62.84] | 63.03 [62.97, 63.13] |
| 복구와 통사 정밀도 | 151.84 [149.30, 155.53] | 149.02 [148.30, 155.86] | 68.42 [68.28, 68.52] | 69.84 [69.70, 69.91] |

모든 실행에서 4,096줄을 찾았다. 복구 입력의 JSON에서 4,096개 절대 바이트 범위와
2,048개 복구 표시가 기존 실행기와 같았다. 복합 질의의 미지원 상태, 경로 정렬을
사용하는 파일 주석 검색과 깨진 문형 파일의 초기화 오류를 회귀로 검증했다. 설치된 문형을
지정한 실제 CLI에서 `사과를 먹었다.`의 `먹었다` 범위를 확인했다. 새 복구와 정밀 실행은
파일의 디코딩 버퍼를 사용하고, 기존 기본 원문 검색은 기존 파일 검색 경로를 사용한다.
