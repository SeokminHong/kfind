# 입력 인코딩 검증과 Windows 측정

Native와 npm CLI의 UTF-8·UTF-16·CP949 파일 및 stdin 결과를 같은 Unicode 원문과 비교합니다.
검색 모드, 입력 범위, LF·CRLF, BOM, CP949 확장 한글, 긴 ASCII 접두부, 잘못된 바이트와
좌표 단위를 검증합니다. UTF-8 기준 반환 범위와 정규화된 결과 해시를 보고서에 보존합니다.

```console
python -X utf8 tools/input-encoding/validate.py --native target/release/kfind.exe --data-dir DATA_DIR --npm packages/kfind/bin/kfind.js --output target/input-validation.json
```

`DATA_DIR`에는 같은 revision의 Full POS, compact component, enriched predicate와 predicate frame을
준비합니다. npm 패키지도 같은 리소스로 빌드합니다. `--runtime native` 또는 `--runtime npm`으로
해당 실행 환경만 검증할 수 있습니다. Windows에서는 PowerShell 5.1·7과 CMD의 코드 페이지
949·65001, 파이프와 파일 출력을 확인합니다. 없는 shell은 `unavailable`로 기록하며 통과 수에
포함하지 않습니다. 실제 Windows Terminal의 화면 표시 검증은 이 실행기의 범위에 포함하지 않습니다.

`--large-auto`는 고정 위키 원본 UTF-8과 CP949 호환 줄의 같은 Unicode 원문을
각각 32 MiB 이상으로 반복합니다. 디코딩 진행 창을 두 번 이상 지나도록 구성하고,
파일·stdin의 전체 JSON 결과·좌표와 선택 인코딩을 확인합니다. 원본 UTF-8 2조건과
UTF-8·CP949·BOM UTF-16 LE/BE의 8조건을 기본 행렬에 추가합니다.

## 인코딩별 CLI 비용

```console
python -X utf8 tools/input-encoding/benchmark.py --baseline BASELINE_EXE --candidate CANDIDATE_EXE --baseline-revision BASELINE_REV --candidate-revision CANDIDATE_REV --data-dir DATA_DIR --output target/input-benchmark.json
```

고정 위키백과 원문의 완전한 줄 중 CP949로 손실 없이 표현할 수 있는 줄을 순서대로 사용합니다.
같은 원문을 디코딩된 UTF-8 기준 1·16·100·256 MiB로 반복하고 인코딩별 물리적 입력 크기와
SHA-256을 기록합니다. `--source`로 다른 원문, `--sizes`와 `--workload`로 비교 범위를 지정합니다.
원문과 기준·후보 실행 파일, 리소스 해시 및 실제 명령을 JSON에 보존합니다.

각 조건은 독립 프로세스 예열 1회 뒤 5회를 측정하고 기준·후보의 실행 순서를 교대합니다.
전체 시간, 첫 stdout 바이트 시간, Windows `GetProcessMemoryInfo`의 PeakWorkingSetSize,
종료 상태, 출력 해시와 진단을 보존합니다. count의 첫 출력은 집계가 끝난 시점이며 첫 일치 시간이
아닙니다. 입력 오류가 있는 행은 `input-error`, 기준선이 제공하지 않는 CP949 Auto는 `unsupported`로
분리합니다. 실패한 실행의 시간으로 검색 처리량을 계산하지 않습니다.

```console
corepack pnpm@10.33.0 --dir site install --frozen-lockfile
node tools/input-encoding/render.mjs target/input-benchmark.json OUTPUT_DIRECTORY
```

같은 원시 관측에서 통계 JSON, 전체 결과 표와 256 MiB SVG 세 개를 생성합니다.
통계는 median/min/max와 nearest-rank p95·p99를 보존합니다. 5회 표본의 p95·p99는
모두 최댓값이므로 장기 지연 분포로 해석하지 않습니다. 처리량은 디코딩된 UTF-8 크기를
사용합니다. Windows에서는 Unix `fcntl`에 의존하는 공통 guard를 사용할 수 없으므로
빌드와 검증을 마친 뒤 다른 측정과 겹치지 않게 순차 실행합니다.

기준선의 CP949 Auto 지원은 UTF-8과 CP949로 저장한 짧은 원문의 실제 검색 결과로
확인합니다. 확인 명령과 관측을 보존하며, 지원하는 직전 후보도 같은 조건으로 비교합니다.

## Literal과 LF 복합 질의

```console
python -X utf8 tools/input-encoding/compare_literals.py --baseline BASELINE_EXE --candidate CANDIDATE_EXE --baseline-revision BASELINE_REV --candidate-revision CANDIDATE_REV --output target/literal-benchmark.json
```

256 MiB ASCII 여러 줄 Literal과 510,000바이트 LF 복합·대안 입력을 비교합니다. 예열 1회 뒤
교대 측정 5회에서 전체 stdout SHA-256, 종료 상태와 진단이 일치해야 합니다. 복합 입력의 count와
JSON Lines는 같은 Unicode 원문과 질의를 사용합니다. 원시 stdout 해시를 보존하고,
JSON은 선택 인코딩 값을 확인한 뒤 `input_encoding` 필드만 제외해 전체 반환을 비교합니다.
객체 키 순서를 정렬하며 좌표·원문·경로·분석 근거를 포함한 필드 값과 배열 순서는 바꾸지
않습니다. 추가 필드가 없는 main도 같은 기준으로 대조할 수 있습니다.

## 혼합 인코딩 디렉터리

```console
python -X utf8 tools/input-encoding/directory.py --baseline BASELINE_EXE --candidate CANDIDATE_EXE --baseline-revision BASELINE_REV --candidate-revision CANDIDATE_REV --data-dir DATA_DIR --output target/directory-benchmark.json
```

4 KiB·64 KiB·1 MiB·16 MiB 파일을 크기별 세 개씩 만듭니다. 기준·후보의 UTF-8 디렉터리와
후보의 UTF-8·CP949·UTF-16 혼합 디렉터리를 예열 1회 뒤 교대 측정 5회로 비교합니다.
파일 재인코딩은 측정 구간 밖에서 수행합니다. 혼합 입력의 기준선 Auto 지원을 가정하지 않으며,
같은 Unicode 원문·경로에서 전체 count 출력·종료 상태·진단이 일치해야 합니다.
