# 문맥 검색 npm 배포 대안

기준 69b6434e411612afaeeedc55b768d7518b80bcfa의 검색 엔진과
후보 8461ba371e37d9a4e16595de48cc6db75e31156c의 패키지 구성을
사용했다. Apple M1 Max, macOS 26.6.2, Rust 1.97.0, Node.js
26.11.1, npm 11.20.0, wasm-pack 0.15.0, Vite 8.1.4 환경이다.

## 실제 설치

| 설치 단위 | npm tarball B | 설치 파일 B |
| --- | ---: | ---: |
| 기존 Core | 15,149,843 | 46,939,803 |
| 독립 Contextual | 1,891,487 | 5,420,711 |
| Core와 Contextual을 담은 subpath 대안 | 17,302,574 | 54,042,651 |
| 독립 문형 파일 | 269,613 (gzip -6) | 1,681,104 |

subpath 대안에는 두 엔진과 선택적으로 읽을 문형 파일을 담았다.
두 대안에서 공통 사전은 각각 한 벌이었다. 독립 Contextual은
사전 파일을 tarball에 담지 않고 로컬 파일, 자체 호스팅 또는
동일 버전 Core의 asset URL에서 얻은 bytes를 초기화할 수 있다.
기본 사용자에게는 기존 tarball 크기를 유지하므로 독립 패키지를
선택했다. 문형은 별도 파일로 유지해 통사만 필요할 때 설치나
다운로드를 선택할 수 있게 했다.

## Node.js 초기화

각 variant의 독립 tarball 설치본에서 외부 사전 없이 모듈을
import하고 `new Kfind()`로 초기화했다. 이후 `먹다`의 기본
전체 반환을 확인했다. 새 프로세스를 사용했고 예열 1회와 실측 5회를
실행했다. 초기화 RSS는 시작부터 초기화 시점까지의 차이다.
값은 중앙값 [최소, 최대]다.

| 실행 | import ms | 엔진 초기화 ms | RSS 증가 B |
| --- | ---: | ---: | ---: |
| 기존 Core | 4.833 [4.769, 5.032] | 20.645 [19.795, 20.832] | 42,615,120 |
| 독립 Contextual | 5.587 [5.224, 5.930] | 20.569 [20.417, 20.905] | 43,630,904 |
| subpath Core | 5.064 [4.795, 5.169] | 20.681 [20.405, 20.829] | 44,450,080 |
| subpath Contextual | 5.330 [5.115, 5.700] | 20.286 [19.914, 20.383] | 43,057,536 |
| 두 독립 패키지 동시 초기화 | 9.110 [9.012, 9.968] | 40.317 [38.961, 40.669] | 70,320,464 |
| 두 subpath 동시 초기화 | 9.320 [9.110, 9.578] | 40.500 [40.314, 40.917] | 71,582,104 |

한 엔진에서 기본 검색과 옵션 모드를 함께 실행할 수 있다. 두
인스턴스를 동시에 초기화한 경우 두 엔진이 각자의 메모리를 사용했다.

## 브라우저 요청과 호환성

Chrome 확장에서 Vite production consumer의 실제 요청 자산과
검색 결과를 확인했다. Core fixture는 한 개의 Core WASM과
요청한 세 개의 공통 사전 파일을 받았다. Contextual fixture의
초기 JS는 2,862바이트이며 첫 검색에서 Contextual JS chunk
13,671바이트와 WASM 2,678,372바이트가 요청됐다. 처음 통사
모드를 누르면 성분 자원 37,321,433바이트가, 정밀 모드를 누르면
문형 1,681,104바이트가 추가됐다. 이 단계들은 Core WASM 요청을
발생시키지 않았다. Core fixture의 JS는 12,358바이트였다.
번들 수치는 압축 전 파일 크기다.

독립 설치에서 Node ESM과 CommonJS, strict TypeScript, Vite
production·SSR, Core/Contextual Smart의 NFC·NFD 전체 결과,
통사와 프레임을 사용하는 실행, 잘못된 포맷·원천, 해제된 객체 및 외부
인스턴스 객체의 거절을 확인했다.

| 산출물 | SHA-256 |
| --- | --- |
| Core tarball | `1b425014e0e18f39c240fca06033d775aeb3df4e6641930b7bab420fed2145f8` |
| Contextual tarball | `bca4f03a4892b652741c92375d5594678148f1d06465efd7b61ccb1b08f4e61e` |
| subpath tarball | `67374ff33fcdf51c5433215ce355f19025f289f7bb926a110a07b1d68fcf855b` |
| 문형 | `3416d1f17761dc0d8a5c8215dc0890257553b73abcefbd5af3959173f13b4e83` |

```sh
scripts/build-npm-package.sh
scripts/check-contextual-package.sh
node scripts/benchmark-contextual-packages.mjs
```
