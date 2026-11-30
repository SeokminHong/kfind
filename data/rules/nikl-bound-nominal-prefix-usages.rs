// 국립국어원 교과서표기 감수 지침 시안, 접두사 예.
// https://www.korean.go.kr/common/download.do?c_file_name=46a12cbb-5997-4e16-9d7b-d96f58b995c4_0.pdf&file_path=etcData
// 大都市: https://www.korean.go.kr/common/download.do?book_seq=355&c_file_name=0736b8dc-bde5-435b-84e8-0ad2bc4fea3f_0.pdf&file_path=bookData
// 大地震: https://krdict.korean.go.kr/m/eng/searchResult?ParaWordNo=47507&currentPage=43&mainSearchWord=%EB%8C%80&nation=eng&searchType=W&sort=W&viewType=A
// 대부분의 분석: 국립국어원 2020-01-16, 어휘의미 말뭉치 연구 분석 사업.
// https://www.korean.go.kr/common/download.do?c_file_name=bdda5df5-1772-4ee2-8d3a-e31143cfe99a.pdf&file_path=reportData
&[
    // '구운'이 굳어진 합성어와 접두사 '군-'의 결합 어휘.
    // 군감자·군고구마: https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=261&pageIndex=1&qna_seq=321212
    // 군만두: https://korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=216&pageIndex=1&qna_seq=322024
    // 군밤: https://www.korean.go.kr/front/mcfaq/mcfaqView.do?mcfaq_seq=8012
    // 접두사 '군-': https://www.korean.go.kr/nkview/nklife/2001_2/2001_0211.pdf
    (
        "군",
        &[
            "군감자",
            "군고구마",
            "군만두",
            "군말",
            "군밤",
            "군불",
            "군살",
            "군소리",
            "군손님",
            "군손질",
            "군식구",
            "군입정",
            "군침",
        ],
    ),
    (
        "대",
        &[
            "대가족",
            "대국민",
            "대기자",
            "대도시",
            "대보름",
            "대부분",
            "대북한",
            "대선배",
            "대성공",
            "대지진",
            // 표준국어대사전 대프랑스^동맹(412086) 및 대-(對)(79514).
            "대프랑스",
        ],
    ),
    ("미", &["미개척", "미성년", "미완성", "미해결"]),
    ("범", &["범세계적", "범태평양"]),
    // 우리말샘 슈퍼^개미(616994), 소매점 명사 슈퍼(537732).
    // 접두사처럼 쓰이는 슈퍼-: https://www.korean.go.kr/nkview/nklife/1996_4/6_2.html
    // 슈퍼스타·슈퍼컴퓨터: https://www.korean.go.kr/common/download.do?c_file_name=a0027c40-ac14-4303-b078-ce97382abf6d_0.pdf&file_path=reportData
    // 슈퍼히어로: UD r2.18 PUD n01122024의 원어 대조.
    // 온용어 슈퍼^서버(2289866), 슈퍼^우퍼(2289900).
    (
        "슈퍼",
        &[
            "슈퍼개미",
            "슈퍼균",
            "슈퍼서버",
            "슈퍼스타",
            "슈퍼쌀",
            "슈퍼우퍼",
            "슈퍼컴퓨터",
            "슈퍼히어로",
        ],
    ),
    ("신", &["신경제", "신기록", "신세대", "신세계"]),
    // 한국어기초사전 72699의 원-(元/原) 용례와 70264의 원유(原油).
    (
        "원",
        &[
            "원뜻",
            "원위치",
            "원유",
            "원이름",
            "원자재",
            "원재료",
            "원저자",
            "원주인",
        ],
    ),
    // 한국어기초사전 정-(正)의 두 뜻에 제시된 결합 어휘.
    // https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=601975
    (
        "정",
        &[
            "정남쪽",
            "정사각형",
            "정삼각형",
            "정조준",
            "정직원",
            "정회원",
        ],
    ),
    ("한", include!("nikl-han-prefix-compounds.rs")),
]
