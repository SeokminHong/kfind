# 질의 계획에 따른 성분 리소스 적재

기준선은 `29735a4049847eb4e0d120692a639a97ce5168ad`, 후보는
`d12fe0d2ec78ab18bc827b5cddef097779ee3270`이다.
Node.js는 준비된 계획이 필수 또는 선택 성분 검증을 수행하는 첫 질의에서 리소스를 읽는다.

## 실행 조건

MacBookPro18,2, arm64, 32 GiB, macOS 26.6.2에서 Rust 1.97.0, wasm-pack 0.15.0,
Node.js v26.11.1을 사용했다. 각 커밋에서 `scripts/build-npm-package.sh`로
릴리스 WASM을 빌드하고 양쪽에 동일한 리소스를 제공했다.

| 리소스 | SHA-256 |
| --- | --- |
| Compact component | `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01` |
| 보강 용언 | `c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03` |
| 기준선 Node WASM | `ef7b590929a5171e76f5777f5e139ae8d245fd832514158317f5d3901b6001ec` |
| 후보 Node WASM | `2237ac0a95519c0c88879f814de5a5d2503018e2107ca2d733806e646a6faaf7` |

```sh
# 각 worktree에서 동일한 자원으로 패키지를 빌드
KFIND_COMPONENT_RESOURCE_DIR="$component_dir" \
KFIND_FULL_POS_RESOURCE_DIR="$full_pos_dir" scripts/build-npm-package.sh

scripts/benchmark-run.sh run --name kfind-20-planned-component -- \
  node docs/benchmarks/assets/2026-12-03-search-resource-planning/measure.mjs \
  "$baseline/packages/kfind" "$candidate/packages/kfind"
```

빌드 순서를 교대로 바꿨다. 질의별로 새 프로세스에서 워밍업 1회와 측정 5회를 실행했다.
초기화는 WASM 모듈 import 뒤 `createKfind()`의 시간이다. 첫 검색은 질의 계획·필요
리소스 적재·검증·검색·직렬화를 포함한다.

## 초기화와 첫 검색

단위는 밀리초다. 각 셀은 중앙값 [최소, 최대]이다.

| 질의 | 기준 초기화 | 후보 초기화 | 기준 첫 검색 | 후보 첫 검색 |
| --- | ---: | ---: | ---: | ---: |
| Exact `v:걷다` | 23.55 [23.29, 23.93] | 23.64 [23.31, 24.02] | 21.31 [20.43, 22.25] | 21.60 [20.83, 22.30] |
| Broad `lit:npm` | 23.58 [23.38, 24.27] | 23.80 [23.40, 24.44] | 162.33 [161.98, 163.22] | 15.69 [15.53, 15.83] |
| Broad `pro:우리` | 23.44 [23.18, 23.80] | 23.49 [23.17, 23.76] | 164.75 [161.74, 166.42] | 165.34 [161.67, 168.89] |
| Smart `adv:매우` | 23.33 [22.85, 23.49] | 23.30 [23.27, 23.40] | 164.21 [163.81, 164.31] | 164.21 [163.62, 164.64] |

성분 검증이 없는 Broad 질의의 첫 검색 중앙값은 90.33% 줄었다. 나머지 측정의
범위는 겹쳤다. Node WASM 크기는 3,225,025바이트에서 3,228,707바이트로 3,682바이트
증가했다.

## 반환 검증

| 질의 | 입력 SHA-256 | 전체 결과 JSON SHA-256 |
| --- | --- | --- |
| Exact `v:걷다` | `a5349de8f28ebe03ce281dd32cf0208307807a714047d4228a4a777b4296a6e1` | `f8ee3f20360f1cb5d60548e194ae489db89085bc59377c92166365b4b4b95b1b` |
| Broad `lit:npm` | `b796ca03d5aca4d49ec274eea359983d36f92829151daf79b2bc58b9051855a9` | `bed829d5ef0641e52b1ccf3e066f0c026acad113a05c3cc09fe2794e750a9862` |
| Broad `pro:우리` | `ad1999f6657381dd4dd9334a00953c7db5f19ab1358856536b067d7ca9e29733` | `c761db8bc8ce4a9eff174e81a516096e0c35f9a8f485ba8d257b0779f9c192e2` |
| Smart `adv:매우` | `ed78527a976d78dd5d9ce1dec575b1257d69b85055748d3e34f5d95c9f68dfc3` | `1b6013a29d629a09bb92766482d398064a0dfec84cae7062c55709a740f6cbae` |

양쪽이 각 질의에서 일치 1건과 같은 결과 JSON을 반환했다. npm 설치본 검사에서
선택적 성분 검증이 찾아낸 `울` 한 범위를 새 엔진의 첫 검색, Smart 질의로 성분을
읽은 뒤의 검색, 같은 매처의 두 차례 실행과 재컴파일 결과에서 확인했다.
Native와 npm CLI 모두 Exact·Broad에 복구 또는 정밀을 조합한 4개 경우에
검색 결과를 출력하기 전에 옵션 오류를 반환했다.
