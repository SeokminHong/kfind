# 밀집 평문 행의 문장 단위 검색

기준 main `663ea60be766dc02e8952d1ea2bb40cb2da24a08`와 후보 코드
`fa526c142e8b5cc061120bfd03b0172656b90049`를
`cargo build --locked --release -p kfind-cli`로 빌드했습니다.
Apple M1 Max와 macOS 26.6.2, Rust 1.97.0 및
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

`사용자가 입력을 검증했다. `를 물리적인 한 행에 반복하고 stdin에서
`n:사용자 v:검증하다`의 일치 줄을 집계했습니다. 빌드마다 한 번 예열한 뒤
순서를 번갈아 다섯 번 새 프로세스로 실행했습니다. 표의 값은 중앙값입니다.

| 범위 | 실제 읽기 (바이트) | 전체 시간 (ms) | 최대 RSS (MiB) | 종료 코드 |
| --- | ---: | ---: | ---: | ---: |
| Auto | 16,777,206 | 2,884.11 → 152.51 | 85.20 → 63.56 | 0 → 0 |
| Text | 16,777,206 | 3,042.33 → 113.42 | 85.94 → 64.08 | 2 → 0 |
| Auto | 33,554,412 | 5,568.45 → 239.43 | 101.22 → 63.55 | 0 → 0 |
| Text | 33,554,412 | 5,978.20 → 167.32 | 101.98 → 64.13 | 2 → 0 |

두 빌드 모두 한 줄을 반환했습니다. Text의 기준 빌드는 표현 경계 확인이 끝나지
않았음을 표시했습니다. 후보는 평문 문장 사이의 경계를 확인해 표현 검색을 완료했습니다.
각 실행의 읽기 바이트, 입력 SHA-256 및 진단 상태는
[원본 관측](assets/2026-12-04-local-delimiters/text-sentences.json)에 기록했습니다.

동일한 문장을 268,435,444바이트로 확장한 파일에서 빌드별로 한 번 더 검사했습니다.
두 범위의 집계는 한 줄이었습니다. Auto의 최대 RSS는 326.78 → 65.19 MiB,
Text는 327.77 → 65.48 MiB였으며 Text의 종료 코드는 2 → 0이었습니다.
[256 MiB 파일의 원본 관측](assets/2026-12-04-local-delimiters/text-sentences-256.json)

한 행에서 문장 끝을 지나 처음 성립하는 Auto 원문 일치, 행 끝 이후의 CRLF와 강조 문단,
열린 Rust 문자열과 블록 주석을 경계 대조군으로 검증했습니다. 상세 출력을 사용하는
경우의 구간과 요약 검색의 일치 줄 및 완료 상태를 비교했습니다.

[복합 Markdown 평가](2026-12-04-input-regions.md#복합-markdown과-품질)의
46,001개 핵심·어절·조각 범위를 파일, stdin과 Node.js WASM 문자열에서 대조했습니다.
확장자가 있는 문자열과 형식 힌트가 없는 문자열을 포함한 네 반환 배열의 UTF-8
범위 해시는 `25388c183bdeba2b7ce529fc751248a8830556170d8a5a621d72beb72dd9e1dc`입니다.

## 재현

```sh
scripts/benchmark-run.sh run --name plain-sentence-count -- \
  python3 docs/benchmarks/assets/2026-12-04-local-delimiters/text_sentences.py \
  BASELINE CANDIDATE RESOURCE_DIR
```

256 MiB 파일은 같은 37바이트 문장을 `floor(268435456 / 37)`회 반복한 원문입니다.
입력 파일을 마지막 인자로 전달하고 `/usr/bin/time -l`에서 최대 RSS를 읽습니다.
