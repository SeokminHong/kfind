use std::env;
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::time::Instant;

use kfind_data::{DataFinePos, PredicateFrames};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let resource = args
        .next()
        .ok_or("사용법 kfind-data-inspect-predicate-frames RESOURCE [POS:LEMMA ...]")?;
    let start = Instant::now();
    let bytes = fs::read(resource)?;
    let read = start.elapsed();
    let start = Instant::now();
    let frames = PredicateFrames::decode(&bytes)?;
    let decode = start.elapsed();
    let size = bytes.len();
    drop(bytes);
    let senses = frames.senses();
    let keys = senses.chunk_by(|left, right| {
        left.lemma == right.lemma && left.source_pos.fine_pos() == right.source_pos.fine_pos()
    });
    let mut latencies = Vec::new();
    for entries in keys {
        let entry = &entries[0];
        let start = Instant::now();
        let found = black_box(frames.lookup(&entry.lemma, entry.source_pos.fine_pos()));
        latencies.push(start.elapsed().as_nanos());
        if found != entries {
            return Err("고유 표제어·품사의 뜻풀이 조회 결과가 전체 목록과 다릅니다".into());
        }
    }
    latencies.sort_unstable();
    let p95 = latencies
        .len()
        .checked_sub(1)
        .map(|_| latencies[(latencies.len() * 95).div_ceil(100) - 1])
        .unwrap_or(0);
    println!(
        "bytes\tsenses\tkeys\tread_ns\tdecode_ns\tlookup_p95_ns\n{size}\t{}\t{}\t{}\t{}\t{p95}",
        senses.len(),
        latencies.len(),
        read.as_nanos(),
        decode.as_nanos()
    );
    for query in args {
        let (pos, lemma) = query
            .split_once(':')
            .ok_or("품사:표제어 형식이 필요합니다")?;
        let pos = DataFinePos::parse(pos).ok_or("지원하는 세부 품사를 입력해야 합니다")?;
        println!("{query}\t{:?}", frames.lookup(lemma, pos));
    }
    Ok(())
}
