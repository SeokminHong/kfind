# 복구 완료 상태와 CLI 실행 비용

2026-12-03, 기준 `7a49f82313cdde5f63b795d7c447a89c19afdb06`, 후보
`e9113cb3fca1e7b0d8a97aac31216ddd445cff88`. 기준 실행 파일은 동일 tree인
`130f494611022aa0f831037113e3ac392bb7b1e1`에서 빌드했다.

`봄봄` 본문 26,733바이트에서 `v:자라다`를 한 번 컴파일하고 Exploratory 모드로
파일 전체를 검색했다. 두 실행은 표준 출력과 기존 진단 필드가 일치했다. 앵커 1,276건,
검증 33건, 경쟁 표면 20건이다. 후보는 `recovery_status: complete`를 함께 반환했다.
리터럴 및 `token` 조합은 표준 검색 결과를 보존하고 `unsupported`를 반환했다. 검색
결과가 없는 지원 질의는 `complete`였다. 긴 입력에서 실제 원문 창의 크기 제한이
걸리는 경우와 복구 계획에서 프로그램 제한이 발생하는 경우는 Rust 검사에서
`verification-limit`을 확인했다. 품질 집계는
[지역 종결형 평가](2026-12-03-regional-polite-ending.md)의 같은 검색 계약을 따른다.

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, `LC_ALL=C`.
기준과 후보의 fresh process를 교대로 실행했다. 각 실행은 예열 1회, 측정 5회다.
본문, 전체 품사 사전과 성분 리소스의 SHA-256은 각각
`c1a59e1d2728e3485bb8be129160538d09363ebff69c437a76baaaedc8f2424b`,
`012a2ecfc9ee049cb48f655eb240fa2ed6fc739dfde01526078a976549246e88`,
`eb59a212200441a7b37554d334541332b6dfc386a77a513c0f63c9660ba9ec42`이다.

```sh
cargo build --locked --release -p kfind-cli --features robust,contextual-evidence --bin kfind-robust
LC_ALL=C /usr/bin/time -l "$runner" 'v:자라다' "$bombom" --policy exploratory \
  --full-pos "$lexicon" --component "$component" --diagnostics --count
```

| 실행 | 전체 지연 초, 중앙값 [최소, 최대] | 최고 RSS KiB, 중앙값 [최소, 최대] |
| --- | ---: | ---: |
| 기준 | 0.06 [0.05, 0.08] | 63,728 [63,584, 64,064] |
| 후보 | 0.06 [0.05, 0.07] | 63,728 [63,616, 64,048] |

전체 지연은 프로세스 시작, 자원 적재, 컴파일, 검색, 결과와 진단 출력을 포함한다.
시스템 `time`의 초 단위 0.01 정밀도에서 두 범위가 겹친다.
