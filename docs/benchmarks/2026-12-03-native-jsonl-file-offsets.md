# Native JSON Lines 파일 기준 바이트 위치

기준선 `eb77d55f8a93d14509ecd40ac5aba325ae045648`, 후보
`646bf482d0a44b0778ba134157d35d34bc2b05d9`. 네이티브 JSON Lines의 일치와 문맥
레코드는 `absolute_byte_offset`을 함께 반환한다. 레코드 안의 범위에 이 값을 더하면
디코딩된 원문 전체의 바이트 범위를 구할 수 있다.

Apple M1 Max, macOS 26.6.2, Rust 1.97.0, release `contextual-evidence` 빌드에서
같은 배포 리소스를 사용했다. UTF-8 `사용자의 입력을 검증했다.\n` 8,192줄을
표준 입력으로 검색했다. 입력은 303,104바이트이며 SHA-256은
`24cea6493ec640a986a88d0793cd2240f083c0fb265cdab7f7fe8c9cdf13182c`다.
독립 프로세스 예열 1회 이후 교대로 각 5회 측정했다. 중앙값 [최소, 최대]다.

| 항목 | 기준 | 후보 |
| --- | ---: | ---: |
| 프로세스 경과 ms | 124.53 [123.58, 126.60] | 125.08 [123.75, 127.42] |
| 최대 RSS MiB | 63.06 [62.98, 63.08] | 63.06 [63.00, 63.17] |
| 출력 바이트 | 6,355,885 | 6,598,639 |

모든 기존 JSON 필드와 일치 범위가 같다. 새 필드로 출력은 242,754바이트, 3.82%
늘었다. 모든 줄의 파일 내 위치를 확인했고 별도 UTF-16 BOM·CRLF 입력에서 일치 및 문맥
레코드가 디코딩된 UTF-8 원문의 위치를 반환하는 것을 확인했다.

```sh
cargo build --locked --release -p kfind-cli --features contextual-evidence
/usr/bin/time -l target/release/kfind --data-dir "$assets" --json 'v:검증하다' < "$input"
```
