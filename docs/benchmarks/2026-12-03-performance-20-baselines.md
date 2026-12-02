# kfind 2.0 장기 성능 기준선

Canonical은 같은 원문과 질의로 다시 실행했을 때 7월 대비 시작 RC의 Embedded Any와
Full POS Any 처리량이 각각 5.0%, 8.4% 늘었다. Embedded Smart의 처리량은 4.4% 줄었다.
13.54 MiB CLI에서는 Any가 70.1%, Smart가 13.9% 느려졌다. 두 workload는 각각 신규
질의의 컴파일·문장 검색과 독립 CLI 프로세스의 초기화·파일 검색을 관측한다.

## 기준선 식별

| 대상 | Git revision | Tree |
| --- | --- | --- |
| 7월 사이트 측정 | `d28fa2790b5592710291c5a90220698065ff8999` | `27caba0f6e809733314b9fed8516b5de9413e37b` |
| 정식 `v1.1.0` | `f849491af84d9fc0eb1d9ea4fc5d7dffa9f48c32` | `42ccd2ebeb1b20406b575efb384736a3dc7dbd5e` |
| #1238 이전 | `556c329ad0a62f081bfac9585ef5fd224d4ed777` | `81022b39263d9dbc7f10912dd073738ac1ec95e2` |
| #1238 머지 | `c56e65e40cface8f2860d7b922d929183b2450e4` | `d0d9b809446439a69224e2f7fe22e0ab2e2cb70c` |
| 시작 main | `7e7188439c5c060b54f08854ad764d2b9c387d86` | `dbf9e4f574a11e25f237c9fab7bd95ad174499c0` |
| 시작 RC | `cc8a3796d1c35518c42a08fbd30082a194106c08` | `deee6bf32937def28a51f08c2efd3f663a512129` |

시작 RC는 로컬 배포 묶음의 `SOURCE-REVISION`으로 확인했다. `MAIN-REVISION`은
`7e718843`이며 제품 소스는 같고 차이는 버전 표기와 KFC 버전 헤더에 있다. 원격
릴리스 보고서의 실행 revision `b6587048`과 사이트 표의 측정 revision `8421e161`도
별도 식별자다. 실제 로컬 RC의 `SHA256SUMS`와 [릴리스 보고서의 스냅숏 체크섬](assets/release-2.0.0-rc.1/SHA256SUMS)을 검증했다.

새로 빌드한 시작 RC와 main에서 strict UD 5,822검사의 raw 차이 680건과 계약 차이
656건이 일치했다. 검토 적용 gold는 양쪽에서 종료 코드 0이었다. 국소 구조 홀드아웃의
NFC와 NFD 실패 각 1건은 `adnominal-head-holdout`이며 실행 시간을 제외한 검증 결과는 같았다.

## Canonical 제품 실행

Apple M1 Max, 32 GiB, macOS 26.6.2 (25G83), Rust·Cargo 1.97.0, Python 3.14.8에서
같은 7월 Canonical 1,000건과 각 revision의 자체 리소스를 사용했다. 독립 프로세스
예열 1회와 순서를 회전한 실측 5회의 중앙값이다. 셀은 cases/s와 p95 µs다.
Any·Token은 component를 공급하지 않았고 Smart는 각 빌드의 component를 사용했다.

| 제품 revision | Embedded Any | Embedded Smart | Embedded Token | Full POS Any | Full POS Smart | Full POS Token |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `d28fa279` | 54,424 / 48.1 | 45,324 / 48.5 | 54,669 / 47.8 | 45,904 / 65.6 | 27,688 / 101.5 | 46,075 / 66.6 |
| `v1.1.0` | 54,674 / 47.7 | 45,351 / 48.6 | 54,677 / 48.2 | 46,188 / 67.4 | 27,962 / 100.9 | 46,209 / 67.8 |
| `556c329a` | 56,938 / 38.4 | 42,047 / 46.6 | 57,813 / 38.0 | 50,232 / 57.2 | 30,436 / 81.0 | 51,040 / 56.7 |
| `c56e65e4` | 56,714 / 39.4 | 43,457 / 43.7 | 57,021 / 39.0 | 46,241 / 62.2 | 30,942 / 78.9 | 48,220 / 60.2 |
| 문형 조회 검증 `7695ec8b` | 57,049 / 38.9 | 43,024 / 43.7 | 57,340 / 39.0 | 46,867 / 61.8 | 30,793 / 79.3 | 47,175 / 61.8 |
| Syntax `efa4d000` | 56,640 / 39.7 | 42,972 / 44.1 | 57,106 / 39.4 | 46,886 / 61.6 | 30,661 / 78.7 | 46,751 / 63.2 |
| Robust `8cfe4780` | 57,035 / 39.0 | 42,823 / 44.7 | 57,401 / 38.7 | 48,013 / 57.8 | 30,595 / 79.4 | 48,543 / 58.3 |
| 시작 main `7e718843` | 56,765 / 38.6 | 43,211 / 44.0 | 57,140 / 38.6 | 49,669 / 56.7 | 30,990 / 77.8 | 49,756 / 57.0 |
| 시작 RC `cc8a3796` | 57,155 / 38.9 | 43,338 / 43.9 | 57,370 / 38.5 | 49,762 / 57.3 | 30,658 / 79.2 | 50,359 / 56.3 |

선택 기능을 추가한 주요 revision에서도 표에는 동일한 Core 실행을 사용했다. 별도 RC
Canonical 1,000건에서도 7월 빌드와 시작 RC의 방향은 같았다. 사이트에 제시된 숫자는
측정 환경과 실행 계약이 함께 바뀌었으므로 이 표의 직접 증감률에 사용하지 않는다.

## 공통 자원 대조

`v1.1.0`이 배포한 Full POS와 KFC 및 같은 보강 용언 파일을 `v1.1.0`, `556c329a`,
`c56e65e4`, 시작 main에서 각각 읽었다. 기존 디코더가 받아들이는 파일만 공급했다.
7월과 RC는 제품의 서로 다른 KFC 버전 헤더를 요구하므로 각 버전 전용 자원으로 기록했다.
시작 main과 시작 RC의 KFC 바이트 차이는 헤더 내 버전 필드에 한정된다.

동일 파일의 Full POS Any에서 #1238의 50,459→50,549 cases/s와 p95 57.0→56.0 µs를
관측했다. 각 revision의 파일을 쓴 50,232→46,241 cases/s와 방향이 다르므로 그
감소를 #1238의 실행기에 귀속할 수 없다. Full POS Smart는 공통 자원에서
30,394→31,046 cases/s였다. Embedded Smart는 정식 `v1.1.0`의 45,469에서 #1238 직전
42,733 cases/s로 낮아졌다. 이 프로필에서는 외부 component 파일의 차이만으로 감소를
설명할 수 없다.

## 대용량 CLI

14,192,640바이트, 458,752줄에 같은 7개 질의를 각각 새 CLI 프로세스로 실행했다.
예열 2회 뒤 순서를 회전해 10회 관측했다. 각 실행에서 실제 `--count` 결과를 읽고
배치별 7개 카운트를 보존했다. 표는 배치 ms의 중앙값 [최솟값, 최댓값]이다.

| 제품 revision | Any | Smart |
| --- | ---: | ---: |
| `d28fa279` | 490.9 [485.5, 500.6] | 2,282.9 [2,277.9, 2,327.6] |
| `v1.1.0` | 490.9 [486.6, 511.6] | 2,303.0 [2,293.7, 2,342.5] |
| 시작 main | 842.7 [838.6, 855.9] | 2,615.5 [2,599.0, 2,627.1] |
| 시작 RC | 835.1 [831.7, 1,348.1] | 2,599.9 [2,587.3, 2,624.6] |

활용형을 수동 열거한 ripgrep은 62.1 [60.9, 72.7] ms였다. 정규식의 일치 줄은
형태 질의와 다르다. 시작 RC와 역사적 빌드의 Any 줄 수는 질의별로 같았다.
Smart의 `되다`는 36,864줄에서 32,768줄로 줄었다. RC Any의 1,348.1 ms 표본도
원시 기록에 포함된다.

## Any의 선택형 자원 비용

동일 자원, 같은 7개 질의로 #812의 부모 `9fdb6144`와 머지 `a88ff076`를 직접
비교했다. [#812](2026-11-16-any-attached-auxiliary.md)는 붙인 보조 용언의 반환 범위를
확장하고 해당 용언 질의가 설치된 KFC를 읽도록 했다. 같은 증가는 원문을 한 번만 넣은
112줄과 4,096회 반복한 13.54 MiB에서 관측됐다.

| 대조 | 112줄 배치 ms | 13.54 MiB 배치 ms |
| --- | ---: | ---: |
| #812 부모 | 236.8 [231.6, 240.3] | 695.6 [687.5, 700.5] |
| #812 머지 | 355.6 [352.7, 361.6] | 813.1 [808.3, 831.3] |
| 시작 main, component 없음 | 236.4 [230.7, 492.6] | 721.3 [716.4, 742.7] |
| 시작 main, component 있음 | 354.9 [351.3, 421.6] | 846.4 [839.2, 873.3] |

같은 main의 component 유무에 따른 차이는 작은 입력에서 118.5 ms, 큰 입력에서
125.1 ms였다. 작은 배치에는 프로세스와 질의 준비, 소량의 검색·출력도 포함된다.
두 제어 실행의 매칭 줄 수는 같으며, 성분 자원을 제외한 실행은 비용 분리에 사용했다.
큰 입력에서 자원을 빼도 7월의 491.6 ms보다 229.7 ms가 더 들었다.

[공통 Full POS를 적용한 중간 revision과 100 MiB·1 GiB 자연 원문 비교](2026-12-03-performance-20-cli-documents.md)

## 원시 관측과 재현

- 7월 Canonical SHA-256 `59c4d84de5cbafd3b134bc132c2fcdfaac75c945323b6f2880ad7ffa6aae7cec`
- 시작 RC Canonical SHA-256 `ad9efd9a90b317556f63aff7f8207f2ee8117bf650dda4702ec120cd97d7dd70`
- CLI 13.54 MiB 원문 SHA-256 `cfd252958729588624625d58e942781f2d1326b36d1690d7c17488fb60862d40`
- 원시 관측 SHA-256 `f5a179468e3e2202f034f27c0c8764c0e3552bdaa23342855f3a9b83aad977ab`
- [실행별 원시 관측](assets/performance-20-historical-baselines.jsonl.gz)

revision별 격리 checkout에서 `cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --bin morph-benchmark-runner`와
`cargo build --locked --release -p kfind-cli --bin kfind`를 실행했다. Canonical은
각 시점의 `tools/morph-compare/python/dataset.py`와 `apply_fixture_contract.py`로
생성했다. [7월 입력](2026-07-24-boundary-profile-site-comparison.md#측정-환경과-입력)과
[RC 입력](2026-12-03-release-2.0.0.md#재현과-기존-비교)의 체크섬을 검증했다.
CLI의 명령, 질의별 시간과 count는 실행별 관측에 있다. Canonical은 그룹 순서를 회전하고
아래 명령으로 실행한다. 새 실행기가 입력 SHA-256을 기록하며 구형 실행기는
실행 전후의 입력 SHA-256과 반환 사례 ID 전체를 확인한다.

```sh
scripts/benchmark-run.sh run --name canonical-history -- \
  /usr/bin/time -l "$runner" boundary "$profile" "$boundary" "$fixture" "$output"
```

Full POS는 `KFIND_FULL_POS_LEXICON`과 `KFIND_ENRICHED_PREDICATES`, component를 읽는
프로필은 `KFIND_COMPONENT_RESOURCE`를 사용한다. 당시 자원은 각각의
`scripts/build-full-pos.sh`와 `scripts/build-component-resource.sh`로 생성하거나
정식 배포 묶음에서 가져왔다. 각 표본에는 실행본과 사용 자원, 원문 전체 반환의
체크섬을 기록했다.
