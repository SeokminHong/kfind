# 성분 자료의 고정 폭 레코드 검증

성분 payload 검증은 이미 길이를 확인한 섹션을 고정 폭 레코드로 순회한다. 레코드마다 전체 payload에서 바이트 오프셋을 재계산하던 경로를 제거했다. 품사 ID, 성분 오프셋 순서, 어절의 전체 범위와 자료 무결성 검사는 계속 적용한다.

`fa15f7891b56338a5524ca986c559ad488b81505`와 이 변경의 Core Node WASM을 M1 Max, macOS 26.6.2, Node.js 26.11.1, rustc 1.97.0, wasm-pack 0.15.0에서 비교했다. 37,321,433바이트 성분 파일(`fb094e7244de83f88f76c1fa9e58491866048bb9d91c1ec6e1663c5c1e5bf1e4`)의 `loadComponentResource` 호출 구간을 쟀다. 파일 읽기와 WASM 초기화는 측정 전에 완료했다. 새 프로세스 한 쌍을 예열로 사용하고 순서를 바꿔 10쌍을 측정했다.

기준 145.38 ms(범위 145.05~148.46 ms)에서 후보 142.80 ms(142.06~145.66 ms)로 1.8% 줄었다. 같은 자료를 사용한 Raw·Markdown·주석의 일반·상세 반환 해시는 같았고 자원 적재 및 조회 후 선형 메모리는 양쪽 모두 65,798,144바이트였다. 브라우저의 네트워크와 UI 작업 시간을 포함한 측정값은 [질의별 자료 준비 보고서](2026-12-04-async-search-resources.md)에 있다.

```sh
node docs/benchmarks/assets/2026-12-04-component-validation/measure.mjs \
  CORE_NODE_WASM_DIRECTORY COMPONENT_FILE
```

[원래 측정값](assets/2026-12-04-component-validation/observations.jsonl)
