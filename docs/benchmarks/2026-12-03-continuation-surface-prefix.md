# 용언 연속형의 표면 접두사 확인 순서

13.54 MiB CLI Any의 큰 비용 중 하나는 현재 용언 연속형 판정이었다. 성분 자원을
빼고 같은 입력을 반복한 CLI 표본에서 연속형 후보 필터의 최상위 프레임은 79개였다.
필터는 실제 문자열이 해당 어미로 시작하는지 확인하기 전에 각 어미의 규칙 ID로
어절 경계와 품사 조건을 계산했다. 표면 접두사가 일치하는 어미에서만 이 조건을
판정하며, 같은 길이의 경쟁 후보 순서와 규칙 적용은 보존한다.

## 13.54 MiB Native CLI Any

Apple M1 Max, 32 GiB, macOS 26.6.2 (25G83), Rust·Cargo 1.97.0 release에서
기준 `7e7188439c5c060b54f08854ad764d2b9c387d86`과 후보
`8564af9d598f3985db834d953ad8703431ddeef1`을 비교했다. 같은 Full POS와
KFC를 읽어 동일한 458,752줄의 파일에서 7개 질의를 독립 프로세스로 실행했다.
동일 순서를 회전하며 2회 예열 뒤 10회 실측했다.

| 배치 시간 | 기준 ms | 후보 ms |
| --- | ---: | ---: |
| 중앙값 [최솟값, 최댓값] | 842.211 [834.027, 865.445] | 763.912 [760.563, 768.293] |

배치 중앙값이 9.3% 줄었다. 7개 질의의 매칭 줄 수는 모두 같다.
macOS arm64 CLI 크기는 8,699,584→8,699,568바이트였다.
[원시 관측](assets/performance-20-continuation-prefix-cli.jsonl.gz)

고정 UD 71,941행, Canonical 명시·자동 품사 각 1,000건, query matrix 2,604건과
hard-negative 45건을 Any·Token·Smart, NFC·NFD에서 비교했다. 총 459,540개 실행의
전체·핵심 범위, 출처, 규칙 근거와 구조 검증 미완료 표시는 같았다.
사례별 출력 체크섬 묶음은 양쪽 모두
`51690613f42afc61f09c22600ab18dc67b81d581d0391f814f3ed0f756cf211b`다.

## 재현

두 checkout에서 `cargo build --locked --release -p kfind-cli --bin kfind`를 실행한다.
[CLI 기준선](README.md#형태-질의와-정규식-검색-기준선)의 원문과 일곱 질의를 사용한다.
두 실행에 동일한 `--data-dir`을 지정한다. 각 배치는 7개의 다음 실행을 포함한다.

```sh
scripts/benchmark-run.sh run --name continuation-prefix -- \
  "$runner" --no-pager --color never --no-filename --data-dir "$resources" \
  --boundary any --count "$query" "$corpus"
```

13.54 MiB 원문의 SHA-256은
`cfd252958729588624625d58e942781f2d1326b36d1690d7c17488fb60862d40`이다.
원시 관측 SHA-256은 `7b92fb69a7d67305c8d51472a5c663014bfc3dedb6c5acb1f6c35fe8c243e463`다.
