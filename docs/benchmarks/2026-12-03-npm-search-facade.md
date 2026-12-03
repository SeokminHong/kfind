# npm 검색 진입점의 초기 실행

기준 JavaScript는 `949db9f952bda23582406fcc1c1365c9cc0ca468`, 후보는
`2f26e7ec2c88a498154f8a380881e8d33c5f4451`의 공개 검색 진입점입니다.
같은 배포 설정으로 빌드한 후보의 WASM과 자원을 두 진입점에서 사용했습니다.
공통 WASM SHA-256은 `e81f8d65e38a068ef347fb271b26c801c33ee740086d2eb7c78aeb84b46a846c`입니다.
정책은 Raw Exact이며 원문 해시는
`b0870638575f8d6db71d3a289ffc3ffcd26f06691911190be6915094ca140789`입니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-npm-search-facade -- \
  node docs/benchmarks/assets/2026-12-03-npm-search-facade/measure.mjs \
  BASELINE/packages/kfind packages/kfind
```

Apple M1 Max, macOS 26.6.2, Node.js 26.11.1에서 새 프로세스로 워밍업 1회 후
실행 순서를 교대로 바꿔 5회 측정했습니다. 두 Exact 반환의 전체 결과가 같았습니다.

| 단계 | 중앙값 ms 기준 → 후보 |
| --- | ---: |
| ESM 진입점 import | 5.657 → 5.634 |
| 엔진 생성 | 24.021 → 23.652 |
| 첫 질의 컴파일 | 50.565 → 50.736 |
| 첫 검색 | 13.070 → 12.854 |

최대 RSS 중앙값은 128.9→128.7 MiB였습니다. 설치 tarball의 ESM과 expert
CommonJS, TypeScript, 브라우저와 SSR 번들 및 CLI도 패키지 검사에서 확인했습니다.
