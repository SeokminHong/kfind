# kfind 기술 사양서

워크스페이스 버전: 2.0.0
문서 역할: 현재 구현과 호환성 계약의 색인

이 문서는 현재 제품 계약만 유지한다. 완료한 작업 순서, 폐기한 대안과 배포 운영 상태는
누적하지 않는다. 재현 가능한 시점별 측정값은 `docs/benchmarks`의 보고서에 둔다.

이 문서는 각 분야의 현행 사양을 가리키는 규범적 색인이다.

- [쿼리 언어와 검색 계획](query-language.md)
- [형태 규칙과 검색 실행](matching.md)
- [규칙 데이터와 사전](resources.md)
- [사용법과 CLI 계약](cli.md)
- [Rust와 JavaScript API](bindings.md)
- [웹과 패키지 배포](distribution.md)
- [검증과 성능](verification.md)

## 0. 제품 계약

이 절은 현재 구현에 적용되는 세부 계약이다. 아래 내용은 뒤 절의 일반 설명보다 우선한다.

### 0.0 제품 목적과 우선순위

- `kfind`는 파일 또는 메모리 문자열에서 한국어 표제어와 활용형을 찾고 원문 범위와 생성
  근거를 반환한다. 큰 원문에서 검증 비용을 줄이기 위해 짧은 질의를 유한한 검색 계획으로
  만들고, 앵커를 찾은 위치의 후보를 검증한다.
- 에이전트 workflow는 명시적 품사, 넓은 경계, 구조화된 출력으로 recall과 scan 처리량을
  우선하고 caller가 문맥으로 false positive를 제거한다. 사람 workflow는 자동 품사와 `smart`
  경계로 precision과 사용성을 우선한다. CLI와 Rust·JavaScript library는 두 workflow에서 같은
  query·span·provenance 계약을 제공한다.
- 명시적 품사와 `smart`를 함께 사용하는 검색은 false negative를 false positive보다 우선해
  줄인다. 고정 development fixture에서 FN을 먼저 최소화하고, 같은 FN이면 FP가 적은 후보를
  선택한다. precision 99.00% 하한과 version-controlled hard-negative의 신규 FP 0은 유지한다.
  문법 근거가 부족한 후보 배제의 제거에는 [별도 평가 기준](verification.md)을 적용한다.
- 품사를 생략한 검색은 질의에 적용할 수 있는 품사 분석을 함께 사용한다. 품질 평가에는
  실행 전에 확정한 평가 데이터, 원래 정답, 음성 선정 조건과 지표 정의를 적용한다.
- 제품 goal은 짧은 query의 bounded compile, 대규모 text의 빠른 scan, 지원하는 형태 범위의
  검증된 recall·precision, 재현 가능한 결과와 offline 실행이다.
- 일치 판정의 근거는 질의 표제어에서 생성한 형태와 원문에서 확인한 문법 구조다. 검색
  품질·비용 비교는 이 검색 작업의 입력과 반환 범위를 기준으로 한다. 외부 형태소 분석기의
  출력은 같은 질의와 원문 범위에 맞춰 채점한다.
- `걸음을 걷다`, `팔을 걷다`, `발을 걸다`의 표제어 질의는 형태 규칙에 따라 모두
  `걸었고`와 일치할 수 있다. 같은 범위에서 문법적으로 성립하는 해석을 제품 계약상 유효한
  후보로 판정하고, 원본 정답과 계약 보정 지표를 각각 집계한다.
- `smart`는 후보가 있는 어절과 그 바로 옆 어절의 제한된 범위에서 compact component
  리소스를 사용한다. 이 근거로 품사, 성분 범위와 뒤따르는 형태의 연결을 검증한다.

### 0.1 규칙 데이터와 품질 기준

[규칙 데이터와 사전](resources.md)

### 0.2 토큰 경계와 phrase 거리

[쿼리 언어와 검색 계획](query-language.md)

### 0.3 CLI 세부 정책

[사용법과 CLI 계약](cli.md)

### 0.4 Web 문서와 playground

[웹과 패키지 배포](distribution.md)

### 0.5 Homebrew 대상

[웹과 패키지 배포](distribution.md)

### 0.6 구조 기반 국소 형태 판정

[형태 규칙과 검색 실행](matching.md)

### 0.7 Rust 라이브러리와 WASM 대상

[Rust와 JavaScript API](bindings.md)

### 0.8 npm 패키지

[웹과 패키지 배포](distribution.md)

## 1. 문서 목적

`kfind`는 에이전트와 사람이 입력한 한국어 표제어 또는 짧은 구(句)를 조사 결합, 어미 결합,
불규칙 활용과 일부 생산적 파생 규칙에 따라 검색 계획으로 컴파일하고, 소스 코드·문서 파일과
메모리 text에서 후보 span을 빠르게 찾는 CLI·library다.

이 도구는 코퍼스 전체를 형태소 분석하지 않는다. 입력 쿼리 쪽에서만 형태 정보를 해석하고, 원문에서는 빠른 문자열 앵커 검색과 국소 검증만 수행한다.

형태 분석은 제품 자체가 아니라 빠른 text matching을 위한 query planning 수단이다. 결과는
후속 문맥 판단에 사용할 span과 생성 근거이며, 완전한 문장 형태 분석이나 의미 해석이 아니다.

제품 설명은 다음 문구를 기준으로 한다.

> 한국어 표제어와 활용형을 빠르게 찾는 코드·문서 검색 CLI

저장소 Markdown 문서는 한국어 정본 하나만 유지한다. 웹사이트는 한국어 원문과
영어 번역을 같은 path의 query별 URL에서 제공하고 사용자가 언어를 전환할 수 있어야 한다.

## 2. 아키텍처

```mermaid
flowchart TD
  Query["질의와 검색 정책"] --> Compile["정규화와 사전 조회 · 후보 프로그램 컴파일"]
  Files["파일 순회와 디코딩"] --> Source["입력 범위 선택"]
  Memory["Rust · JavaScript 원문"] --> Source
  Source --> Raw["원문 바이트"]
  Source --> Project["문서 또는 주석의 논리 영역과 원문 매핑"]
  Compile --> Match["앵커 탐색과 국소 형태 검증"]
  Raw --> Match
  Project --> Match
  Match --> Phrase["질의 순서와 간격에 따른 구 결합"]
  Compile --> Advanced["Smart 질의 단위의 입력 복구 · 정밀 검증과 구 결합"]
  Raw --> Advanced
  Project --> Advanced
  Match -. 표준 후보 .-> Advanced
  Phrase --> Result["원문 범위와 검색 완료 상태"]
  Advanced --> Result
  Result --> Output["CLI 행·열 또는 Rust UTF-8 · JavaScript UTF-16 범위"]
```

네이티브의 줄 단위 Raw 검색은 입력을 스트리밍한다. Auto는 다음 배치에서 앞선 검색
결과가 바뀌지 않는 문장 경계를 확인해 디코딩한 접두부를 검색하고 순서대로 출력할 수 있다.
문서·주석 검증 결과는 물리 범위로 출력한다. 주석 내부의 Markdown은 매핑을 합성해
표현 구분자로 나뉜 물리 조각을 함께 보존한다.

### 실행 작업 메모리

네이티브 실행은 기본 256 MiB의 용량 한도에서 작업자별 작업 공간과 최대 4 MiB의
출력 대기열 몫을 정한다. 자료가 필요한 만큼 작업 공간을 사용한다. 작업자 수와 Markdown 파서에 전달할
영역 크기는 배정한 작업 공간에 맞춘다. 정렬 출력이 앞선 파일을 읽을 때 작업자는
대기열이 차 있어도 파일별 채널을 통해 레코드를 직접 전달할 수 있다.
직접 전달에서는 소비자가 레코드를 해제할 때 작업자가 그 공간을 다시 사용한다.

디코더는 작업자에게 배정한 입력 용량과 진행 창 상한 안에서 확장을 예약한다. Auto는 표현이 독립적인
문장 경계에서 Raw 검증이 필요로 하는 양쪽 문맥을 유지하며 앞선 검색 범위를 확정한다.
디코더가 작업 공간을 채우면 확정 가능한 경계를 검사한다. 최상위 인라인 링크와
이미지의 긴 목적지는 중첩 괄호와 이스케이프 상태를 유지하며 원문 저장소로 넘긴다.
Text는 표시 텍스트와 목적지 뒤쪽의 표현을 물리 좌표에 대응한다. Auto는 저장소에서
Raw 검색에 필요한 바이트를 제한된 구간으로 읽고 표현 결과와 순서대로 병합한다.
확인하지 못한 표현에는 표현 처리 제한을 기록하며, 다른 안전한 진행점이 없는 입력은
입력 오류로 보고한다.

Markdown 파서는 원문 바이트와 구조 생성에 관여하는 구분자의 수를 바탕으로
파서와 좌표 대응 자료의 비용을 추정한다. 작업 공간을 넘는 영역은 독립 경계에서 나눈다.
전체 파싱은 추정 비용이 배정량에 들어가는 경우에 수행한다. 지역 배치가 공유하는 참조 정의와
영역 목록은 수집할 공간을 먼저 계산한다. 작업 공간 안에서 표현 경계를 확정하기 어려우면
표현 처리 제한을 완료 상태에 기록한다. 연속 주석은 논리 텍스트와 좌표 대응의 추정 비용을
확인한 뒤 구간을 추가한다.

고급 복합 검색은 표준 후보 배열, 복구 근거의 보존 자료와 파서 작업 공간을 나눠 쓴다.
실행 배분은 복합 후보 배치에 필요한 공간을 반영해 동시 작업자 수를 결정한다.
후보 배열과 보존할 복구 근거는 공간을 확인한 뒤 확장한다. 같은 후보의 근거가 교체되면
보존량의 차이만 반영한다. 배치를 다시 나눌 때는 결합과 검증에 필요한 원문 문맥을 유지한다.
표준 후보의 정밀 상세 근거는 결과를 선택한 뒤 만든다.
작업 공간 안에서 검증 범위를 구성할 수 없으면 검증 제한을 완료 상태에 기록한다.

Auto는 원문과 표현 양쪽에서 확정한 결과를 원문 좌표 순으로 병합한다. Text의 최상위
HTML 주석과 코드 펜스는 열린 상태를 유지해 완결된 구간을 입력에서 해제한다. Auto는
최상위 HTML 주석 안의 원문 검색을 진행한다. 여러 줄
원문 Literal은 청크 끝에 질의 길이에 해당하는 겹침을 남겨 청크와 줄을 가로지르는
일치를 찾는다. 출력이 참조하는 원문은 임시 저장소에 보존할 수 있다.
네이티브 문맥 출력은 앞 문맥의 원문 범위와 줄 번호를 유지한다. 해당 범위는 원문
저장소의 입출력 구간에 맞춰 순회하며 한 줄씩 레코드를 만든다.

불변 사전, 공유 질의 계획, 호출자가 수집한 결과, 할당기와 런타임의 상주 비용,
임시 저장소에 쓴 원문과 중간 자료는 구분해 기록한다. 최대 RSS는 프로세스 전체에서
측정한다.

기본 실행 경로에는 Kiwi, Lindera, MeCab 계열 분석기를 포함하지 않는다. 런타임 모델 다운로드도 하지 않는다.

같은 품사에서 형태 구조가 같은 동음이의어와 동형이의어는 문맥 의미로 구분하지 않는다.
한 표제어에서 생성 가능한 표면형이면 모두 검색 결과로 인정한다. 다만 whole/component
분해, 품사 또는 인접 문장 성분 배치가 다른 경우에는 bounded 구조 근거로 구분한다.
둘 이상의 분석이 주변 조사·어미 결합 및 문장 성분 배치에 모두 들어맞으면
각 분석의 후보를 유지한다.
사전에서 어절 전체의 형용사 관형형을 직접 확인할 때, 내부의 연결형 조합이
동사 관형형으로도 읽힌다는 사실만으로 그 동사를 어절의 성분으로 인정하지 않는다.
원천 성분 정렬이나 어절 전체의 동사 활용이 그 분석을 뒷받침하면 보존한다.
국소 검증은 조건 어미의 체언 결합, 논항 구성, 관형형과 관형격의 피수식어,
수량구, 부사 수식, 부정과 보조 용언의 결합 근거를 조사한다. 판정에 필요한
주변 분석이 부족하면 해당 제약으로 후보를 제외하지 않는다.
후보의 결합 제약을 위반하는 원문 범위를 확인했을 때 해당 분석을 제외한다.
다른 분석이 성립하거나 더 낮은 비용을 갖는 경우, 성분 생략이 가능하거나
국소 자료가 충분하지 않은 경우에는 후보를 보존한다. 명사의 의미 부류나
사전 용례에 나타난 결합 선호로 분석의 불성립을 판정하지 않는다.
분리된 사전 어미 경로의 완결성을 확인할 때 높임·과거·추측의
선어말 어미만으로 어절 끝을 설명할 수 없다. 표준 문장의 국소 관계
진단에서는 [언어 변종이 확인된 분리 어미](../data/rules/syntax-variant-endings.rs)를
원천 형태와 함께 문법 역할이 미확정인 후보로 기록한다.
국소 진단의 분리 조사 경로는 같은 표기의 다른 격 조사 결합을
부사격의 근거로 사용하지 않는다. 부사격 원천 레코드는 보존하고
이 경우 역할을 미확정으로 기록한다.
국소 관계 진단은 관계를 지지하는 어절 경로를 기록한다. 중간 어절의
경로를 확인할 수 없으면 연결을 미확정으로 둔다. 명사구의 핵심 체언에
관형격이나 부사격 조사가 붙어도 수식 관계를 기록한다. 부사 자체에는
체언 수식 관계를 만들지 않는다. 보조 용언의 관형형은 선행 용언과의
결합 및 뒤 명사구의 수식을 같은 어절 경로로 설명할 수 있다.
앞선 격 성분과 뒤 술어 사이에 관형형과 부사격 체언이 바로 붙어
있는 경우, 두 어절을 하나의 부사어로 사용하는 후보 경로를 기록한다.
여러 관계를 함께
선택할 때는 동일 어절의 형태 경로가 일치하는지와 한 수식 성분에
서로 다른 직접 피수식어를 지정했는지를 각각 검사한다.
보조 용언 관계는 해당 선행 경로의 연결 어미를 확인한다. 정렬되지
않은 융합형에는 사전 활용이 같은 원문 범위를 뒷받침해야 한다.
어미 뒤에 체언이 확인되더라도 그 체언이 다음 절의 성분일 수 있다.
이때 어미의 활용과 어절 경계는 각각 검증한다.
모음으로 끝나는 체언 뒤의 지정사 인용 축약형은 체언과 어미의 결합을
검증한다. 같은 표면에 동사의 명령 인용형이나 주제 조사 분석이 가능해도
별도로 성립하는 지정사 분석을 보존한다.
양보를 나타내는 평서 인용 축약형 `-ㄴ대도/-는대도/-대도`와
명령 인용 축약형 `-래도/-으래도`는 앞선 활용의 받침, 품사와 선어말어미
조건을 확인하고 연결형 전체를 소비한다. 지정사의 `-래도`는 명령과 별도의
인용 연결형 경로에서 확인한다.
완결 절에서 별도 음절 `-을`이 용언의 관형형으로만 분석되는지
확인한다. 뒤의 명령 인용형과 종결 용언이 모두 술어로만 쓰이면
관형절을 독립 서술이나 명사화로 처리할 수 없다. 인용형 뒤에서 종결
용언에 이르는 범위가 같은 절의 부사로 이어지면 그 어절도 확인한다.
관형형과 인용형 사이 또는 인용형과 종결형 사이의 줄·문단 구분자는
절의 범위를 가른다.
짝이 확인된 큰따옴표와 작은따옴표는 직접 인용문 안에 마침표가
생략되어도 종결 용언 뒤에서 인용절을 닫는다.
동형 품사로 생성된 분석도 해당 경로가 명령 인용 어미를 소비하면
같은 관형절 제약을 적용한다.
명사구나 다른 절로 분석될 수 있는 중간 어절, 체언 결합이나
별도 분절이 가능한 경로는 보존한다.
문장 첫 어절에 연결형이 쓰일 때 그 절의 주어가 생략될 수 있다.
첫 어절 뒤의 쉼표는 접속 부사와 용언 활용을 가르는 근거가 되지 않는다.
어절을 닫는 `-나/-으나` 활용 뒤에 같은 어절의 문자가 남으면
해당 활용 경로가 그 범위를 완성할 수 없다. 어미를 더 길게
소비하는 다른 활용 경로는 각자의 반환 범위로 검증한다.
사전 격자로 어미를 보완할 때도 현재 관형형 `-는`의 어간 결합
조건을 적용한다. 동사, 존재 형용사와 사전에 활용이 명시된
형용사, 선어말 어미가 결합한 활용은 각자의 형태 근거로 검증한다.
어간 바로 뒤의 `-는데/-는지/-는걸`과 감탄형은 해당 결합
조건을 검증한다. `-는다`로 시작하는 활용은 동사에 적용한다.
보조 용언 뒤의 어미는 선행 본용언의 품사로 제한하지 않는다.
모음 연결형 뒤에 붙인 보조 동사 `가지고`와 준말 `갖고`는
보조사까지 검사해 허용되는 활용 범위를 반환한다.
금지 보조 용언의 짧은 활용은 문장 경계를 넘지 않는 인접
어절의 `-지` 연결을 검증한다. 연결형에 붙은 조사와 조사 축약은
원래 결합을 복원해 검증한다.
부정 보조 용언에 필요한 `-지` 연결의 부재를 판정할 때 앞 문장의 연결형은
근거 범위에서 제외한다. 구두점의 역할이나 인용·괄호의 범위가 불확실하면
더 넓은 문맥에서 연결형의 가능성을 확인한다.
사전에 별도의 연결 어미 결합이 명시된 보조 용언은 해당 형태도 검증한다.
보조 형용사 `못하다`는 `-다(가)` 연결이 가능한 경우에도 검색한다.
선행 `-지` 연결과 조사 축약의 품사를 하나로 판정할 수 있으면 사전에 명시된
보조 동사·보조 형용사의 결합 제약을 적용한다. 다른 선행 결합 또는
독립 용언으로 성립하는 출처는 각각 유지한다.
앞선 어절은 연결 어미 뒤에 조사가 결합할 수 있는 범위에서 선행 용언 후보로
검토한다. 어간의 사전 분석이 없더라도 연결형의 가능성을 보존한다.
공백 뒤에 바로 나타난 어미 음절은 선행 어간과 결합한 형태의 근거가 될 수 없다.
어간 끝음절 `하`와 조사 축약을 포함한 어절 내부의 연결 가능성은 보존한다.
명사 합성어의 접두사 교정은 사전에 표시된 전체 표제어와
원본 분절의 두 성분이 일치할 때 첫 성분의 품사에 적용한다.
명사에 한자 주석이 있으면 주석과 일치하는 사전 분석에서 해당 범위의
비명사 품사가 확인될 때 명사 후보를 제외한다. 같은 범위의 명사 분석이
있거나 사전의 성분 정보가 불완전하면 후보를 유지한다.

예:

```text
검색어: 걷다

길을 걸어 갔다.     match
전화를 걸어 봤다.   match
```

두 번째 결과는 의미상 `걸다`지만, 문맥 판별은 이 제품의 범위가 아니다.

```text
검색어: v:박다

값이 한 박자 늦게 저장된다.   full-POS smart: no match
못을 박자 바로 고정됐다.      full-POS smart: match
```

첫 번째 `박자`는 앞 관형사와 whole 명사 분석이 만드는 체언 frame을 선택한다.
`boundary=any`는 두 표면을 모두 후보로 반환하고 caller가 문맥을 판별한다.

```text
검색어: v:주다

주지 스님이 법회를 열었다.   full-POS smart: match
사탕을 주지 말자.            full-POS smart: match
```

`주지`는 통째 명사와 `주다`의 `-지` 연결형으로 각각 성립합니다. `smart`는
어절과 연결형의 범위를 검증하고, 뒤 어절이 체언으로 분석되는 경우에도 연결형을 유지합니다.

## 3. 핵심 구현 계약

[형태 규칙과 검색 실행](matching.md)

### 3.1 검색 앵커와 후보 판정을 분리한다

[형태 규칙과 검색 실행](matching.md)

### 3.2 용언 분류와 활용 생성을 분리한다

[형태 규칙과 검색 실행](matching.md)

### 3.3 합성 가능한 어휘 특성을 사용한다

[형태 규칙과 검색 실행](matching.md)

### 3.4 한 표제어의 복수 분석을 보존한다

[형태 규칙과 검색 실행](matching.md)

### 3.5 사전과 명시적 품사로 용언을 판별한다

[형태 규칙과 검색 실행](matching.md)

### 3.6 확장, 경계와 품사를 분리한다

[형태 규칙과 검색 실행](matching.md)

## 4. 사용자 사용법

[사용법과 CLI 계약](cli.md)

### 4.1 기본 검색

[사용법과 CLI 계약](cli.md)

### 4.2 품사 강제

[사용법과 CLI 계약](cli.md)

### 4.3 구(句) 검색

[사용법과 CLI 계약](cli.md)

### 4.4 검색 범위 제어

[사용법과 CLI 계약](cli.md)

### 4.5 해석 확인

[사용법과 CLI 계약](cli.md)

### 4.6 사람과 에이전트의 권장 경로

[사용법과 CLI 계약](cli.md)

## 5. 범위와 비범위

### 5.1 지원 범위

지원하는 큰 품사 범주는 다음과 같다.

| 범주   | 세부 범주                           | 기본 동작                            |
| ------ | ----------------------------------- | ------------------------------------ |
| 체언   | 명사, 대명사, 수사, 의존명사        | 기본형, 복수 표지, 조사 연쇄 검증    |
| 용언   | 동사, 형용사, 지정사, 일부 보조용언 | 어간 교체, 어미 결합, 축약 검증      |
| 수식언 | 관형사, 부사                        | literal과 품사별 경계, 선택적 보조사 |
| 관계언 | 조사                                | 이형태 묶음과 경계 검증              |
| 독립언 | 감탄사                              | literal과 토큰 경계                  |
| 기타   | 코드 식별자, 외국어, 숫자           | literal                              |

체언 뒤 조사 연쇄에서 보조사 `도`는 체언에 바로 붙거나 `에`, `에서`,
`께서` 등과 결합할 수 있다. 문법격 조사 `이/가`, `을/를`, `의` 뒤의
`도`는 같은 조사 연쇄로 소비하지 않는다.

`smart`는 사전에서 명사 파생 접미사로 정렬한 범위를 명사 검색에서
제외한다. 접미사가 더 큰 복합어 안에 있어도 같은 기준을 적용하며,
같은 범위에 사전의 체언 분석이 있으면 그 후보는 유지한다.

명사와 관형사가 겹치는 표면이 띄어 쓴 명사구의 첫 성분으로 사전에
정렬되어 있으면, `smart`는 그 명사 성분과 관형사 후보를 유지한다.

같은 표면의 서로 다른 명사 분절은 원문에 있는 한자 병기와 사전의 정렬을
대조한다.

문헌에서 확인된 `탈-` 파생 학설 이름과 그 이름에 사람을 나타내는
`-자`를 붙인 명사는 학설 이름의 성분을 반환할 수 있다.

사람을 가리키는 명사 앞의 `이들`은 사람들을 가리키는 대명사로
분석한다. 해당 명사가 관형격 조사를 취해 후임을 나타내는 명사를
꾸미면 문두의 `이에 따라`도 사안을 가리키는 대명사 분석을 따른다.
명령이나 지시를 전달한 대조 연결절 바로 뒤에서 거부의 목적어로
쓰인 `이를`은 전달된 내용을 가리킨다. 같은 절에 주격이나 주제 표지가
있으면 문두 `이에`도 앞서 언급한 사안을 받는 대명사로 분석한다.
행위를 나타내는 용어를 명시하고 그 허용 여부를 이어서 논하는
문장에서는 허용 동사의 목적어 `이를`을 대명사로 분석한다.
그 발언을 여는 문두 `이에 대해`는 발화자와 같은 인용문의 허용 논의를
확인해 앞서 언급한 사안을 받는 대명사로 분석한다.

`하고`는 체언에 붙는 비교·동반·접속 조사로 소비한다. 같은 범위에
동사 활용이 성립하면 각 분석에 해당하는 후보를 검사한다.

모음이나 울림소리 받침 뒤에서 `-하기`가 `-키`로 줄면 명사형으로
검색하며, 뒤에 붙은 조사 연쇄를 검증한다.

과거 선어말 어미 뒤에 경북 방언의 종결 어미 `-제`가 붙으면
어절 끝까지 반환한다.

연결 어미 `-고`의 구어형 `-구`는 용언 어간 또는 높임·시제 선어말 어미
뒤에서 어절 끝까지 검색한다.

`-아/-어` 뒤에 붙여 쓴 보조 용언 `오다`의 `온`과
`왔-` 활용을 본용언의 검색 범위에 포함한다.

높임 선어말 어미 `-(으)시-` 뒤의 연결형 `-어`와 그 축약형에
보조 용언 `보다`가 붙으면 그 활용까지 본용언의 검색 범위에 포함한다.

붙여 쓴 보조 용언이 명사형으로 끝나고 형태에 맞는 조사가 이어지면
조사까지 본용언의 검색 범위에 포함한다.

동사 뒤에 붙는 `-고 싶다`의 준말 `-고프다`는 활용한 어절 전체를
본용언의 검색 범위에 포함한다.
독립 형용사의 활용과 이 준말이 같은 어절에서 성립하면 각각의 품사와
활용 범위를 검증한다.

`-(으)면서` 뒤에 붙은 시작점 조사 `부터`와 서술격 `(이)다`를
어절 끝까지 반환한다.

### 5.2 비범위

현재 제품은 다음을 제공하지 않는다.

- 일반 목적 문장 형태소 분석기 또는 tokenizer API
- 형태소 분석기 자체의 최고 처리량·정확도 경쟁
- 문서 전체 형태소 분석
- 문맥 의미 기반 동음이의어 구분
- 임의 활용형의 표제어 역분석
- 동의어, 유의어, 의미 검색
- 사용자 정규식
- 치환 기능
- 방언, 고어, 비표준 활용의 포괄적 지원
- 문장 단위 구문 분석
- 무제한 어미 연쇄 생성

입력 `걸어`는 기본적으로 literal 또는 미등록 체언 후보로 처리한다. `걸어`에서 `걷다`와 `걸다`를 역추론하는 기능은 별도 후속 범위다.

## 6. 쿼리 언어와 파싱

[쿼리 언어와 검색 계획](query-language.md)

### 6.1 토큰화

[쿼리 언어와 검색 계획](query-language.md)

### 6.2 AST 구조

[쿼리 언어와 검색 계획](query-language.md)

### 6.3 분석 결과

[쿼리 언어와 검색 계획](query-language.md)

### 6.4 query analyzer 인터페이스

[쿼리 언어와 검색 계획](query-language.md)

## 7. 중간 표현과 검색 계획

[쿼리 언어와 검색 계획](query-language.md)

### 7.1 상위 구조

[쿼리 언어와 검색 계획](query-language.md)

### 7.2 핵심 span과 토큰 span

[쿼리 언어와 검색 계획](query-language.md)

### 7.3 표면형 provenance

[쿼리 언어와 검색 계획](query-language.md)

## 8. 한국어 음절 처리

[형태 규칙과 검색 실행](matching.md)

### 8.1 내부 정규화

[형태 규칙과 검색 실행](matching.md)

### 8.2 필요한 음절 연산

[형태 규칙과 검색 실행](matching.md)

## 9. 형태 규칙 엔진

[형태 규칙과 검색 실행](matching.md)

### 9.1 세 계층

[형태 규칙과 검색 실행](matching.md)

### 9.2 어미 모델

[형태 규칙과 검색 실행](matching.md)

### 9.3 공통 규칙

[형태 규칙과 검색 실행](matching.md)

### 9.4 어휘 사전이 필요한 교체

[형태 규칙과 검색 실행](matching.md)

### 9.5 필수 활용 범위

[형태 규칙과 검색 실행](matching.md)

## 10. 품사별 컴파일 규칙

[형태 규칙과 검색 실행](matching.md)

### 10.1 체언

[형태 규칙과 검색 실행](matching.md)

### 10.2 대명사와 수사

[형태 규칙과 검색 실행](matching.md)

### 10.3 동사와 형용사

[형태 규칙과 검색 실행](matching.md)

### 10.4 관형사

[형태 규칙과 검색 실행](matching.md)

### 10.5 부사

[형태 규칙과 검색 실행](matching.md)

### 10.6 조사

[형태 규칙과 검색 실행](matching.md)

### 10.7 감탄사

[형태 규칙과 검색 실행](matching.md)

## 11. 앵커 계획

[형태 규칙과 검색 실행](matching.md)

### 11.1 앵커 선택 원칙

[형태 규칙과 검색 실행](matching.md)

### 11.2 적응형 matcher

[형태 규칙과 검색 실행](matching.md)

### 11.3 program 제한

[형태 규칙과 검색 실행](matching.md)

## 12. 검색 실행 엔진

[형태 규칙과 검색 실행](matching.md)

### 12.1 파일 순회

[형태 규칙과 검색 실행](matching.md)

### 12.2 파일 읽기와 줄 검색

[형태 규칙과 검색 실행](matching.md)

### 12.3 검증 단계

[형태 규칙과 검색 실행](matching.md)

### 12.4 phrase 결합

[형태 규칙과 검색 실행](matching.md)

### 12.5 병렬 출력

[형태 규칙과 검색 실행](matching.md)

### 12.6 표현 형식과 원문 좌표

[형태 규칙과 검색 실행](matching.md#126-표현-형식과-원문-좌표)

## 13. 인코딩과 바이너리 정책

[사용법과 CLI 계약](cli.md)

## 14. CLI 사양

[사용법과 CLI 계약](cli.md)

### 14.1 기본 구문

[사용법과 CLI 계약](cli.md)

### 14.2 주요 옵션

[사용법과 CLI 계약](cli.md)

### 14.3 context와 출력 호환 옵션

[사용법과 CLI 계약](cli.md)

### 14.4 종료 코드

[사용법과 CLI 계약](cli.md)

### 14.5 표시 언어

[사용법과 CLI 계약](cli.md)

### 14.6 Agent 통합 관리

[사용법과 CLI 계약](cli.md)

## 15. 출력 사양

[사용법과 CLI 계약](cli.md)

### 15.1 기본 출력

[사용법과 CLI 계약](cli.md)

### 15.2 쿼리 설명

[사용법과 CLI 계약](cli.md)

### 15.3 match 설명

[사용법과 CLI 계약](cli.md)

### 15.4 JSON Lines 출력

[사용법과 CLI 계약](cli.md)

## 16. 데이터 사양

[규칙 데이터와 사전](resources.md)

### 16.1 저장소 구조

[규칙 데이터와 사전](resources.md)

### 16.2 용언 사전

[규칙 데이터와 사전](resources.md)

### 16.3 빌드 산출물

[규칙 데이터와 사전](resources.md)

### 16.4 사용자 사전

[규칙 데이터와 사전](resources.md)

### 16.5 사전 bootstrap 전략

[규칙 데이터와 사전](resources.md)

### 16.6 외부 사전 데이터 정책

[규칙 데이터와 사전](resources.md)

## 17. Rust 기술 스택

[웹과 패키지 배포](distribution.md)

## 18. crate 구조

```text
crates/
  kfind/
    public engine, compiled matcher, library errors

  kfind-wasm/
    wasm-bindgen API, JavaScript option parsing, match serialization

  kfind-cli/
    args, output, exit status, shell completion

  kfind-query/
    lexer, AST, POS inference, query plan

  kfind-morph/
    Hangul operations, lexicon, endings, alternations, consumption

  kfind-matcher/
    anchor planning, memmem/Aho-Corasick, grep_matcher adapter

  kfind-search/
    ignore walk, grep-searcher integration, parallel output

  kfind-data/
    data validation and binary compilation

  kfind-testkit/
    fixture loader, reference backend, corpus generator
```

## 19. 참조 구현과 검증 전략

[검증과 성능](verification.md)

### 19.1 최적화 엔진과 참조 엔진을 분리한다

[검증과 성능](verification.md)

### 19.2 단위 테스트

[검증과 성능](verification.md)

### 19.3 속성 테스트

[검증과 성능](verification.md)

### 19.4 퍼징

[검증과 성능](verification.md)

### 19.5 정답 corpus

[검증과 성능](verification.md)

#### 19.5.1 현실 기술 코퍼스 blind fixture

[검증과 성능](verification.md)

### 19.6 외부 분석기 비교

[검증과 성능](verification.md)

### 19.7 독립 형태소 벤치마크

[검증과 성능](verification.md)

### 19.8 형태 질의와 정규식 검색 기준선

[검증과 성능](verification.md)

## 20. 성능 사양

[검증과 성능](verification.md)

### 20.1 목표

[검증과 성능](verification.md)

### 20.2 검색 corpus

[검증과 성능](verification.md)

### 20.3 측정 구간

[검증과 성능](verification.md)

### 20.4 회귀 정책

[검증과 성능](verification.md)

## 21. Native package 배포

[웹과 패키지 배포](distribution.md)

### 21.1 배포 형태

[웹과 패키지 배포](distribution.md)

### 21.2 formula 설치 항목

[웹과 패키지 배포](distribution.md)

### 21.3 Homebrew bottle 배포

[웹과 패키지 배포](distribution.md)

### 21.4 Chocolatey 배포

[웹과 패키지 배포](distribution.md)

### 21.5 릴리스 자동화

[웹과 패키지 배포](distribution.md)

## 22. 보안과 견고성

- 메모리에 일괄 적재하는 full POS와 component resource는 각각 128 MiB, enriched predicate와
  user lexicon text는 각각 16 MiB로 제한한다. Native CLI는 metadata의 크기를 먼저 거부하고
  metadata가 없거나 읽는 중 파일이 바뀌는 경우에도 `limit + 1` byte까지만 읽어 상한을 다시
  검사한다. 검색 대상 파일은 스트리밍 검색 계약에 따라 읽는다.
- candidate program 수에 상한을 둔다.
- phrase matcher의 DP 상태는 검증된 atom span 수의 합에 비례하며, 전체 조합용 API의 중간
  partial 수에는 명시적 상한을 둔다.
- 사용자 사전 파싱 오류에는 파일명과 줄 번호를 표시한다.
- symlink 순환을 방지한다.
- 검색 결과, 검색 중 issue, 초기화 오류를 포함한 모든 사람이 읽는 출력에 escape 정책을 적용해 제어 문자가 터미널 동작을 바꾸지 않게 한다.
- JSON에는 원문 제어 문자를 정상 escape한다.
- 파일 경로가 유효 UTF-8이 아니어도 처리한다.
- broken pipe에서 panic하지 않는다.
- matcher와 constraint resolver는 unsafe 없이 구현하는 것을 기본 원칙으로 한다.

## 23. 제품 인수 기준

다음 조건을 모두 만족해야 한다.

1. 코퍼스 전체 형태소 분석기 없이 동작한다.
2. `걷다`에서 불규칙 분석의 `걸어`, `걸었다`, `걸으면`, `걸으셨다`와 규칙 분석의 `걷어`, `걷었다`를 모두 찾는다.
3. `듣다`에서 `들어`를 만들고 `걸어`를 만들지 않는다.
4. `묻다`에서 규칙형과 ㄷ 불규칙형을 모두 검색한다.
5. `예쁘다`에서 `예뻐`, `예쁜`, `예쁠`을 찾고 `예쁘어`를 만들지 않는다.
6. 체언에서 모든 조사 문자열을 미리 전개하지 않고 verifier로 처리한다.
7. phrase query를 후보 문자열 데카르트 곱 없이 span 결합으로 처리한다.
8. 동일 표면형의 모든 생성 근거를 JSON에서 보존한다.
9. 1 GiB corpus benchmark와 rg -F 비교 보고서가 있다.
10. Homebrew로 설치한 뒤 네트워크 접속 없이 실행된다.
11. macOS arm64에서 formula test가 통과한다.
12. 사용자 사전 없이도 핵심 불규칙 fixture가 통과한다.
13. Homebrew 기본 설치에서 full POS lexicon이 로드되고, 사전 누락 시 명확한 진단을 출력한다.
14. 공개 Rust 라이브러리가 동일한 query plan과 matcher를 사용해 메모리 입력을 검색한다.
15. 공개 라이브러리와 핵심 의존 crate가 Rust 1.97의 `wasm32-unknown-unknown` target에서
    빌드된다.
16. `kfind` npm 산출물의 Node smoke test, TypeScript declaration 검사와
    `npm pack --dry-run`이 통과한다.
17. native package는 compact component resource를 `share/kfind`에 설치하고 resource 누락·손상 시
    component `smart` query를 초기화 오류로 종료한다.
18. WASM binary는 compact artifact를 포함하지 않고, 외부 또는 별도 정적 asset bytes를 받은
    생성자에서 schema·source·digest를 검증한다. 한국어기초사전 명사의 문형 근거도
    이 asset에서 읽는다.
19. man page와 한국어 README가 사람용 무품사 기본 경로와 에이전트 자동화 경로를 구분하고,
    에이전트 예시는 명시적 품사, `any`, 기본 사전 모드와 JSON 출력을 사용한다.
20. 품사를 생략한 held-out 검색의 품질·성능 benchmark가 별도 fixture와 보고서 절로 존재한다.
21. `kfind --init`은 TTY checkbox, 반복 `--agent`, 비TTY stdin에서 같은 agent 대상 집합을
    설치한다.
22. Claude Code, Codex와 Gemini CLI의 project skill 경로에 같은 원본의 `SKILL.md`,
    `SessionStart` 지침 hook과 shell tool 실행 전 kfind hook을 설치하며, 기존 agent 설정과
    다른 hook을 보존하고 `custom`은 skill 원문 외의 내용을 stdout에 섞지 않는다.
23. 관리하지 않는 기존 skill은 보존하고 init 실패를 exit code 2와 escape된 진단으로 보고한다.
24. Homebrew formula는 agent skill 원본을 설치하고 project link가 stable `opt` 경로를 사용해
    upgrade 뒤 새 원본을 가리킨다.
25. 일반 text 검색의 POSIX TTY와 Windows console/ConPTY stdin/stdout은 검색 중 결과를
    점진적으로 표시하는 resize 가능한 내장 pager에서 긴 match 줄을 match별 행으로 펼치고
    target 앞뒤 비율에 맞춰 생략하며, `--no-pager`, non-terminal과 agent JSON 출력은 기존
    stdout stream을 유지한다.
26. 배포용 full POS와 compact component resource로 전체 morphology gold를 실행했을 때 자동 품사
    coverage를 포함한 모든 positive와 negative case가 기대값과 일치한다.
27. 설치된 agent hook은 session마다 한국어 형태 검색에 kfind를 사용하라는 지침을 주입한다.
    한글 pattern의 `rg`·`grep` 계열 shell tool call은 고정 문자열 모드를 명시했을 때 허용하고
    그 밖에는 거부한다. 한글 path·glob, pattern file과 kfind 호출은 허용한다.
28. Tagged release의 Windows x64 archive와 Chocolatey package가 같은 checksum 계약을 사용하며,
    archive의 `kfind.exe`는 동적 MSVC·UCRT 의존성이 없고 `--check-data`와 local Chocolatey
    install smoke test가 통과한다.
29. Windows Terminal과 같은 ConPTY 안의 PowerShell에서 일반 text 검색을 실행하면 내장 TUI가
    열리고, resize와 아래 화살표 이동을 반영한 뒤 `q` 입력으로 alternate screen과 raw mode를
    복구하며 정상 종료한다.

## 24. 공개 코드 인터페이스

[Rust와 JavaScript API](bindings.md)

데이터베이스와 외부 인덱스에서 검색할 때는 질의로부터 원문 후보 조건을 만들고
같은 matcher로 전체 후보 원문을 검증한다. 인덱스는 원문 문자열의 특징을 저장한다.
지원하지 않는 후보 연산은 더 넓은 조회로 완화할 수 있다.

- [외부 인덱스 조회 계약](../docs/retrieval.md)
- [SQLite 사용 가이드](../docs/sqlite.md)

## 25. 제품 원칙

`kfind`의 핵심은 “모든 문장을 분석하는 것”이 아니라 다음 세 가지다.

```text
표제어를 정확히 해석한다.
검색 가능한 형태 규칙을 유한한 계획으로 컴파일한다.
원문에서는 긴 고정 앵커를 찾고 필요한 위치만 검증한다.
```

이 원칙을 지키면 형태 품질은 사전과 규칙 fixture로 개선할 수 있고, 검색 성능은 기존의 검증된 파일 순회·바이트 검색 계층을 활용해 유지할 수 있다.

## 26. 참고 자료

- [Unicode Standard Annex #15, Unicode Normalization Forms](https://www.unicode.org/reports/tr15/)
- [Unicode 17.0 Core Specification, Chapter 3](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-3/)
- [국립국어원 한국어 어문 규범](https://korean.go.kr/kornorms/regltn/regltnView.do)
- [Rust `aho-corasick` documentation](https://docs.rs/aho-corasick/)
- [Rust `memchr::memmem::Finder` documentation](https://docs.rs/memchr/latest/memchr/memmem/struct.Finder.html)
- [Rust `ignore` documentation](https://docs.rs/ignore/)
- [Rust `grep-searcher` documentation](https://docs.rs/grep-searcher/)
- [Rust `grep-matcher` documentation](https://docs.rs/grep-matcher/)
- [Rust `grep-printer` documentation](https://docs.rs/grep-printer/)
- [Homebrew Formula Cookbook](https://docs.brew.sh/Formula-Cookbook)
- [Homebrew Bottles](https://docs.brew.sh/Bottles)
- [Homebrew Taps](https://docs.brew.sh/How-to-Create-and-Maintain-a-Tap)
- [우리말샘 저작권 정책](https://opendict.korean.go.kr/service/copyrightPolicy)
- [우리말샘 Open API 안내](https://opendict.korean.go.kr/service/openApiInfo)
- [KoParadigm repository](https://github.com/Kyubyong/KoParadigm)
- [KoParadigm paper](https://arxiv.org/abs/2004.13221)
- [mecab-ko-dic repository](https://bitbucket.org/eunjeon/mecab-ko-dic)
