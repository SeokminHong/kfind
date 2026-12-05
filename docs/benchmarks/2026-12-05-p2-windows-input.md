# Windows 입력 계약과 공통 레코드 실행 비용

2026-12-05에 Windows Native와 npm의 인코딩·출력 계약 및 CLI 실행 비용을 비교했다.
측정 대상 후보는 `b70a232e91043c2f5d5b4fe78339a2e7cf7c5b7f`다.
이 보고서는 해당 산출물의 관측을 보존한다.

## 환경과 재현

- Windows 11 Home 10.0.26300, AMD Ryzen 7 7800X3D, 한국어 시스템 locale.
- Rust 1.97.1, `cargo build --release --locked -p kfind-cli`, Windows x86-64 정적 CRT.
- Python 3.14.5, Node.js 26.1.0, pnpm 10.33.0.
- Windows PowerShell 5.1.26100.9818, PowerShell 7.6.9, CMD 코드 페이지 949·65001.
- 성능 기준선은 `f91768577746a3327e326e618c4391452d962fe8`다. LF 복합 질의는 JSON
  인코딩 필드가 같은 `3c9d92c7f9104207fd3957fdece992478660f52d`를 기준선으로 사용했다.
- 후보 실행 파일 SHA-256은 `91d7ed6723a1484308e7111ae1dcb3f0d1984ee45c0a652afd5744fcc57f91f0`다.
  기준선 실행 파일, 리소스, 생성 입력의 SHA-256과 실제 명령은 각 원시 JSON에 있다.

```powershell
cargo build --release --locked -p kfind-cli
python -X utf8 tools/input-encoding/validate.py --native target/release/kfind.exe --data-dir target/p2/current-resources --npm packages/kfind/bin/kfind.js --output target/p2/windows-input-final.json
python -X utf8 tools/input-encoding/benchmark.py --baseline target/p2/baseline/kfind.exe --candidate target/release/kfind.exe --baseline-revision f91768577746a3327e326e618c4391452d962fe8 --candidate-revision b70a232e91043c2f5d5b4fe78339a2e7cf7c5b7f --data-dir target/p2/current-resources --output target/p2/windows-encoding-integrated.json
python -X utf8 tools/input-encoding/compare_literals.py --baseline target/p2/pre-unification/kfind.exe --candidate target/release/kfind.exe --baseline-revision 3c9d92c7f9104207fd3957fdece992478660f52d --candidate-revision b70a232e91043c2f5d5b4fe78339a2e7cf7c5b7f --output target/p2/windows-literals-integrated.json
node tools/input-encoding/render.mjs docs/benchmarks/assets/2026-12-05-p2-windows/b70a232e/encoding.json docs/benchmarks/assets/2026-12-05-p2-windows/b70a232e
```

리소스는 같은 소스의 `scripts/build-component-resource.sh`와 `scripts/build-full-pos.sh`로
준비했다. Native 데이터 디렉터리에는 compact component, Full POS, enriched predicate와
predicate frame을 넣었다. npm은 `scripts/test-npm-package.sh`로 같은 리소스를 포함해 빌드했다.
Windows에서 공통 benchmark guard는 Unix `fcntl` import 오류로 실행할 수 없었다.
빌드·기능 검증을 먼저 마치고 다른 성능 측정 없이 두 실행기를 순차 실행했다.

## 입력과 출력 검증

[원시 검증 결과](assets/2026-12-05-p2-windows/b70a232e/validation.json)의 1,809건이
통과했다. 없는 shell은 없었다. 다음 항목을 UTF-8 기준의 전체 반환 값·종료 상태·진단과
대조했다. 이는 디코딩 불변성 검사이며 독립적인 검색 품질 gold의 혼동행렬과 구별한다.

- UTF-8·UTF-16 LE/BE의 BOM·명시적 지정, CP949 Auto와 세 별칭의 파일·stdin 입력.
- Smart·Exact·Broad·Derived·Literal·Fuzzy·Precise·결합 검색, 단일·복합·대안 질의,
  Auto·Raw·Text·Comments, 한글 경로와 CRLF.
- CP949 현대 한글 전체, `뷁`·`똠`, 긴 ASCII 접두부, UTF-8로도 유효한 첫 CP949 쌍,
  EUC-KR 부분집합, 손상 바이트와 혼합 인코딩 디렉터리.
- Native UTF-8 바이트 좌표와 npm UTF-16 코드 단위 좌표, 선택 인코딩 메타데이터.
- PowerShell 5.1·7과 CMD의 코드 페이지 949·65001, UTF-8 JSON 파이프·파일 출력,
  CP949 입력의 Native ANSI 출력.

`npm pack --ignore-scripts`의 16,143,653바이트 tarball을 새 디렉터리에 설치한 뒤
CP949 파일을 검색했다. 설치된 CLI가 인코딩 `cp949`, 좌표 단위 `utf16-code-units`의
200개 결과를 반환했다. Windows portable DLL 검사와 ConPTY의 TUI 이동·resize·종료
검사도 통과했다. Windows Terminal의 한글·강조 표시와 `q` 종료는 사용자가 직접 확인했다.

## 인코딩별 프로세스 비용

고정 위키백과 1 MiB 원문에서 CP949로 손실 없이 표현할 수 있는 완전한 줄만 순서대로
사용했다. 디코딩된 UTF-8 기준 1·16·100·256 MiB를 만들고 각 인코딩으로 저장했다.
원본 원문 SHA-256은 `ff9b0a1698e624f0a1ac4cf3cfddd527942bbd6c8029c6dacb7a7cfce2437b98`다.
원문 전체를 CP949로 표현할 수 있다는 뜻은 아니다.

각 조건은 새 프로세스 예열 1회 뒤 5회를 기준·후보 순서로 교대했다. 대표값은 중앙값이다.
전체 시간, 첫 stdout 바이트, PeakWorkingSetSize와 출력 SHA-256을 보존했다.
count의 첫 stdout은 집계 종료 시점이다. nearest-rank p95·p99는 표본 5개에서 최댓값이며
장기 지연 분포로 해석하지 않는다. 성공한 비교 행의 출력과 상태는 일치했다.

| 256 MiB 원문 / 지정 | Literal 미적중 기준→후보 (ms) | 품사 Smart Raw count 기준→후보 (ms) | 후보 RSS Literal / Smart (MiB) |
| --- | ---: | ---: | ---: |
| UTF-8 / Auto | 547.98→407.93 | 1,134.18→1,001.52 | 10.67 / 60.98 |
| UTF-8 / UTF-8 | 678.44→404.79 | 1,266.17→992.10 | 10.67 / 60.97 |
| CP949 / 명시 | 708.60→694.83 | 1,292.16→1,281.51 | 10.75 / 60.93 |
| CP949 / Auto | 미지원→694.47 | 미지원→1,279.41 | 10.75 / 61.04 |
| UTF-16 / Auto | 683.74→656.04 | 1,281.39→1,254.96 | 10.68 / 61.01 |

UTF-8 Auto의 Literal 중앙값은 25.56%, 품사 Smart Raw count는 11.70% 감소했다.
CP949의 작은 차이는 표본 범위를 함께 보며 확정적인 개선으로 일반화하지 않는다.

![256 MiB Literal 미적중 시간](assets/2026-12-05-p2-windows/b70a232e/literal-missing.svg)

![256 MiB 품사 Smart Raw count 시간](assets/2026-12-05-p2-windows/b70a232e/smart-raw-count.svg)

기본 Auto Smart `걷다`는 1 MiB에서 완료했지만 16 MiB 이상에서는 기준·후보 모두
`no settled boundary` 오류로 종료했다. 기준선의 완료 36행·입력 오류 12행·미지원 12행과
후보의 완료 45행·입력 오류 15행을 분리했다. 오류 시간은 처리량과 증감 비교에서 제외했다.
이 입력의 진행 경계 문제를 성공한 대형 Raw 검색으로 대체해 보고하지 않는다.

[전체 60행 표](assets/2026-12-05-p2-windows/b70a232e/table.md) ·
[원시 관측](assets/2026-12-05-p2-windows/b70a232e/encoding.json) ·
[중앙값·min/max·p95/p99](assets/2026-12-05-p2-windows/b70a232e/summary.json)

## LF 복합 질의와 레코드 생산

510,000바이트의 같은 원문에서 LF를 포함한 복합·괄호 대안 질의의 count와 JSON Lines를
비교했다. 예열 1회 뒤 교대 측정 5회에서 전체 stdout SHA-256·종료 상태·진단이 일치했다.
이는 공통 레코드 경로와 후보 검증 개선을 포함한 후보 전체의 비용 비교다.

| 입력·출력 | 기준 중앙값 (ms) | 후보 중앙값 (ms) | 증감 |
| --- | ---: | ---: | ---: |
| 256 MiB ASCII 여러 줄 Literal count | 65.27 | 65.95 | +1.04% |
| LF 복합 count | 2,332.03 | 28.23 | −98.79% |
| LF 괄호 대안 count | 2,346.09 | 30.30 | −98.71% |
| LF 복합 JSON Lines | 2,404.71 | 166.98 | −93.06% |
| LF 괄호 대안 JSON Lines | 2,393.98 | 163.86 | −93.16% |

ASCII 결과는 개선을 주장하지 않는다. 해당 비교의 기준선은 감사 기준 main과 다르며,
M1 main 비교에서 관측한 ASCII 회귀는 [M1 통합 보고서](2026-12-05-p2-m1-integration.md)에
별도로 남겼다. [전체 원시 관측과 입력 해시](assets/2026-12-05-p2-windows/b70a232e/literals.json)

## 혼합 크기·인코딩 디렉터리

고정 위키 원문의 CP949 호환 줄에 `뷁 똠`을 붙이고, 4 KiB·64 KiB·1 MiB·16 MiB
파일을 크기별 세 개씩 만들었다. 같은 경로·Unicode 원문 12개의 UTF-8 크기는
53,686,260바이트다. 혼합 입력은 크기별 UTF-8·CP949·BOM UTF-16 한 개씩이며
물리적 크기는 46,860,634바이트다. 파일 재인코딩은 측정 구간 밖에서 수행했다.

`--raw --threads 1 --sort path --no-pager`에서 예열 1회 뒤 순서를 교대한 새 프로세스
5회를 측정했다. 세 구성의 전체 stdout SHA-256·종료 상태·진단이 일치했다.
기준선의 혼합 인코딩 Auto 지원을 가정하지 않고, UTF-8 입력의 기준·후보와 후보 내의
인코딩 비용을 구별한다. 아래 시간은 중앙값이다.

| 검색 | 기준 UTF-8 (ms) | 후보 UTF-8 (ms) | 후보 혼합 (ms) | 후보 혼합 RSS (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Literal 미적중 count | 174.55 | 147.22 | 175.77 | 10.88 |
| 품사 Smart Raw count | 324.56 | 301.11 | 328.87 | 61.30 |

```powershell
python -X utf8 tools/input-encoding/directory.py --baseline target/p2/baseline/kfind.exe --candidate target/release/kfind.exe --baseline-revision f91768577746a3327e326e618c4391452d962fe8 --candidate-revision b70a232e91043c2f5d5b4fe78339a2e7cf7c5b7f --data-dir target/p2/current-resources --output target/p2/windows-directory-integrated.json
```

[명령·입력 해시와 전체 원시 관측](assets/2026-12-05-p2-windows/b70a232e/directory.json)
