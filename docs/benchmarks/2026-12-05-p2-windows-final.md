# Windows P2 최종 입력·검색 검증

2026-12-05. 기준은 `f91768577746a3327e326e618c4391452d962fe8`, 제품 후보는
`8df91f27a70816d046b1fb79cfac4bb6ba32254f`다. 환경은 Windows 11 10.0.26300,
Ryzen 7 7800X3D, Rust 1.97.1, Python 3.14.5, Node.js 26.1.0과 pnpm 10.33.0이다.
양쪽 CLI는 `cargo build --release --locked -p kfind-cli`와 정적 CRT로 빌드했다.

## 측정 방법

고정 위키백과의 CP949 호환 줄을 순서대로 사용해 디코딩된 UTF-8 기준
1·16·100·256 MiB를 만들었다. 원본 SHA-256은
`ff9b0a1698e624f0a1ac4cf3cfddd527942bbd6c8029c6dacb7a7cfce2437b98`다.
각 인코딩 파일의 바이트 수·SHA-256, 실행 명령, 리소스·실행 파일 해시는
[원시 관측](assets/2026-12-05-p2-windows/8df91f27/encoding.json)에 있다.

조건마다 새 프로세스 예열 1회와 측정 5회를 수행하고 기준·후보 실행 순서를 교대했다.
대표값은 중앙값이다. 첫 stdout, 전체 시간과 Windows PeakWorkingSetSize를 수집했다.
count의 첫 stdout은 집계 종료 시점이다. 표본 5개의 nearest-rank p95·p99는 최댓값이며
장기 꼬리 지연의 추정값으로 해석하지 않는다. 처리량은 디코딩된 UTF-8 바이트를 사용한다.
품질 보정은 성능에 적용하지 않았다.

후보 60행은 모두 완료했다. 기준은 완료 36행, CP949 Auto 미지원 12행,
16 MiB 이상 Smart Auto 입력 오류 12행이다. 기준의 CP949 Auto 지원 여부는 실제
UTF-8·CP949 확인 파일을 검색해 판정했다. 오류와 미지원은 처리량 비교에서 제외했다.
양쪽이 완료한 조건의 종료 상태·진단·전체 stdout 해시가 일치했다.

```powershell
cargo build --release --locked -p kfind-cli
python -X utf8 tools/input-encoding/benchmark.py --baseline target/p2/baseline/kfind.exe --candidate target/release/kfind.exe --baseline-revision f91768577746a3327e326e618c4391452d962fe8 --candidate-revision 8df91f27a70816d046b1fb79cfac4bb6ba32254f --data-dir target/p2/current-resources --output target/p2/windows-encoding-final.json
node tools/input-encoding/render.mjs target/p2/windows-encoding-final.json docs/benchmarks/assets/2026-12-05-p2-windows/8df91f27
python -X utf8 tools/input-encoding/compare_literals.py --baseline target/p2/baseline/kfind.exe --candidate target/release/kfind.exe --baseline-revision f91768577746a3327e326e618c4391452d962fe8 --candidate-revision 8df91f27a70816d046b1fb79cfac4bb6ba32254f --output target/p2/windows-literals-main.json
python -X utf8 tools/input-encoding/directory.py --baseline target/p2/baseline/kfind.exe --candidate target/release/kfind.exe --baseline-revision f91768577746a3327e326e618c4391452d962fe8 --candidate-revision 8df91f27a70816d046b1fb79cfac4bb6ba32254f --data-dir target/p2/current-resources --output target/p2/windows-directory-final.json
```

## 256 MiB 입력

| 원문 / 지정   | Literal 미적중 기준→후보 (ms) | 품사 Smart Raw 기준→후보 (ms) | Untagged Smart Auto 후보 (ms) |
| ------------- | ----------------------------: | ----------------------------: | ----------------------------: |
| UTF-8 / Auto  |                  575.72→95.74 |               1,164.95→692.50 |                      5,749.29 |
| UTF-8 / 명시  |                  704.04→93.17 |               1,319.59→712.75 |                      5,740.16 |
| CP949 / 명시  |                 752.81→408.75 |             1,309.48→1,007.10 |                      6,112.43 |
| CP949 / Auto  |                 미지원→397.59 |               미지원→1,030.03 |                      6,137.01 |
| UTF-16 / Auto |                 726.36→363.05 |               1,329.90→992.25 |                      6,002.94 |

Smart Auto의 기준은 모두 오류 또는 미지원이다. UTF-8 Auto 후보의 RSS 중앙값은
Literal 10.65 MiB, Smart Raw 60.95 MiB, Smart Auto 78.26 MiB다.
전체 조건의 min·median·p95·p99·max는 [요약](assets/2026-12-05-p2-windows/8df91f27/summary.json)과
[표](assets/2026-12-05-p2-windows/8df91f27/table.md)에 있다.

![Literal 미적중](assets/2026-12-05-p2-windows/8df91f27/literal-missing.svg)
![품사 Smart Raw](assets/2026-12-05-p2-windows/8df91f27/smart-raw-count.svg)
![Untagged Smart Auto](assets/2026-12-05-p2-windows/8df91f27/smart-auto-count.svg)

## 작은 입력과 여러 줄 질의

1 MiB Smart Auto 중앙값은 UTF-8 Auto 83.27→84.62 ms(+1.62%),
UTF-8 명시 81.66→85.35 ms(+4.52%), CP949 명시 81.34→85.44 ms(+5.04%),
UTF-16 Auto 82.06→88.25 ms(+7.54%)다. 작은 입력의 실행 비용 감소를 주장하지 않는다.

| Raw Literal                 | 기준 (ms) | 후보 (ms) |
| --------------------------- | --------: | --------: |
| 256 MiB ASCII 여러 줄 count |     68.01 |     76.58 |
| 510,000 B LF 복합 count     |  2,508.00 |     29.49 |
| 510,000 B LF 대안 count     |  2,503.42 |     33.19 |
| 510,000 B LF 복합 JSON      |  2,503.77 |    178.98 |
| 510,000 B LF 대안 JSON      |  2,568.56 |    181.78 |

ASCII 여러 줄은 12.6% 느려졌다. JSON 비교는 추가된 `input_encoding`만 검증 후
제외하고 모든 반환 값과 배열 순서를 대조했다. 객체 키 순서는 정규화했다.
원시 stdout SHA-256과 정규화 해시를 모두 보존했다.
[main 기준 전체 표본](assets/2026-12-05-p2-windows/8df91f27/literals-main.json) ·
[인코딩 필드가 같은 중간 기준 대조](assets/2026-12-05-p2-windows/8df91f27/literals.json)

## 혼합 디렉터리

4 KiB·64 KiB·1 MiB·16 MiB 파일을 각각 3개씩 검색했다. 같은 디코딩 원문을
UTF-8만 사용하거나 UTF-8·CP949·UTF-16으로 나눠 저장했으며 변환은 측정 밖에서 수행했다.
예열 1회 뒤 5회 측정한 중앙값이고, 모든 구성의 전체 stdout 해시가 일치했다.

| 검색           | 기준 UTF-8 (ms) | 후보 UTF-8 (ms) | 후보 혼합 (ms) |
| -------------- | --------------: | --------------: | -------------: |
| Literal 미적중 |          180.31 |           86.16 |         115.21 |
| 품사 Smart Raw |          334.31 |          242.32 |         275.21 |

[입력 해시·명령·전체 관측](assets/2026-12-05-p2-windows/8df91f27/directory.json)

## 입력·플랫폼·배포 검증

최종 Native는 인코딩·셸 검증 918건을 통과했다. 32 MiB 초과 원본 UTF-8과
CP949 호환 원문의 네 인코딩을 파일·stdin으로 검색해 전체 JSON·좌표·메타데이터를
대조했다. [최종 Native 검증](assets/2026-12-05-p2-windows/8df91f27/validation-native.json.gz)

npm의 901건은 같은 WASM·입력 어댑터를 사용한 앞선 통합 검증 결과다.
전체 1,819건과 최종 Native 918건은 별도 실행이며 한 실행의 결과로 합치지 않았다.
[Native·npm 통합 검증](assets/2026-12-05-p2-windows/273dc902/validation.json.gz)
PowerShell 5·7, CMD CP949·UTF-8의 한글 경로·파이프, 잘못된 입력과 혼합 디렉터리를
포함한다. Windows Terminal의 CP949 한글·일치 강조와 `q` 종료는 사용자가 직접 확인했다.

최종 CLI는 12,915,200 B이며 기준은 13,123,072 B다. Windows 빌드 WASM은
3,943,899 B이며 같은 환경의 기준 WASM을 만들지 않아 증감률은 계산하지 않았다.
최종 npm tarball은 16,143,245 B, 압축 해제 크기는 47,502,675 B다.
별도 소비자 디렉터리에 tarball을 설치하고 CP949 200건을 검색했다.
이 배포 검사는 원시 검색 성능 측정과 구분한다.

## 적용 범위

필터 없는 고정 위키 원문 256 MiB는 Auto로 완료한다. 별도 Wikimedia 연속 원문의
100 MiB·1 GiB Auto는 기준·후보 모두 확정 경계를 찾지 못하는 제한이 남아 있다.
그 입력의 완료된 Raw 성능과 전체 반환 검증은 [M1 최종 보고서](2026-12-05-p2-m1-quality.md)에 있다.
작은 Auto와 ASCII 여러 줄의 불리한 결과를 포함해 모든 경로의 성능 불변을 주장하지 않는다.
