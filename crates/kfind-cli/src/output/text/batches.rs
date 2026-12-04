use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::ops::Range;
use std::path::Path;

use kfind_query::QueryPlan;
use kfind_search::SearchLine;

use super::{
    MATCH_COLOR, OutputOptions, RESET_COLOR, ResolvedColor, content_range, explain, token_ranges,
    write_prefix, write_safe_source,
};

#[derive(Default)]
pub(crate) struct MatchBatches {
    first_start: Option<usize>,
    matches: usize,
    pending_colors: BTreeMap<usize, usize>,
    colors: Option<BufWriter<File>>,
    explanations: Option<BufWriter<File>>,
}

impl MatchBatches {
    pub(crate) fn append(
        &mut self,
        line: &SearchLine,
        plan: &QueryPlan,
        options: OutputOptions,
        content_end: usize,
    ) -> io::Result<()> {
        if self.first_start.is_none() {
            self.first_start = line.matches.first().map(|matched| matched.span.start);
        }
        if options.color == ResolvedColor::Enabled {
            for range in token_ranges(line, content_end) {
                self.add_color(range);
            }
            if let Some(last) = line.matches.last() {
                self.flush_colors_before(last.span.start)?;
            }
        }
        if options.explain_match && !line.matches.is_empty() {
            explain::write_numbered_match_explanations(
                temp_writer(&mut self.explanations)?,
                line,
                plan,
                options.language,
                self.matches,
            )?;
        }
        self.matches += line.matches.len();
        Ok(())
    }

    pub(crate) fn finish(
        mut self,
        writer: &mut impl Write,
        path: &Path,
        line: &SearchLine,
        plan: &QueryPlan,
        options: OutputOptions,
    ) -> io::Result<()> {
        let content = content_range(&line.source)?;
        self.append(line, plan, options, content.end)?;
        self.flush_colors_before(usize::MAX)?;
        write_prefix(writer, path, line, options, b':', self.first_start)?;
        let mut cursor = content.start;
        if let Some(spool) = self.colors.take() {
            let mut spool = BufReader::new(rewind(spool)?);
            while let Some(range) = read_range(&mut spool)? {
                write_safe_source(writer, &line.source, cursor..range.start)?;
                writer.write_all(MATCH_COLOR)?;
                cursor = range.end;
                write_safe_source(writer, &line.source, range)?;
                writer.write_all(RESET_COLOR)?;
            }
        }
        write_safe_source(writer, &line.source, cursor..content.end)?;
        writer.write_all(b"\n")?;
        self.write_explanations(writer)
    }

    pub(crate) fn write_explanations(self, writer: &mut impl Write) -> io::Result<()> {
        if let Some(spool) = self.explanations {
            io::copy(&mut rewind(spool)?, writer)?;
        }
        Ok(())
    }

    fn add_color(&mut self, range: Range<usize>) {
        let mut start = range.start;
        let mut end = range.end;
        if let Some((&prior, &prior_end)) = self.pending_colors.range(..=start).next_back()
            && prior_end >= start
        {
            start = prior;
            end = end.max(prior_end);
            self.pending_colors.remove(&prior);
        }
        while let Some((&next, &next_end)) = self.pending_colors.range(start..=end).next() {
            end = end.max(next_end);
            self.pending_colors.remove(&next);
        }
        self.pending_colors.insert(start, end);
    }

    fn flush_colors_before(&mut self, frontier: usize) -> io::Result<()> {
        while let Some((&start, &end)) = self.pending_colors.first_key_value() {
            if end >= frontier {
                break;
            }
            let writer = temp_writer(&mut self.colors)?;
            writer.write_all(&start.to_le_bytes())?;
            writer.write_all(&end.to_le_bytes())?;
            self.pending_colors.pop_first();
        }
        Ok(())
    }
}

fn temp_writer(spool: &mut Option<BufWriter<File>>) -> io::Result<&mut BufWriter<File>> {
    if spool.is_none() {
        *spool = Some(BufWriter::new(tempfile::tempfile()?));
    }
    Ok(spool.as_mut().expect("initialized spool"))
}

fn rewind(spool: BufWriter<File>) -> io::Result<File> {
    let mut file = spool.into_inner().map_err(|error| error.into_error())?;
    file.rewind()?;
    Ok(file)
}

fn read_range(reader: &mut impl Read) -> io::Result<Option<Range<usize>>> {
    let mut start = [0; size_of::<usize>()];
    let mut end = [0; size_of::<usize>()];
    if reader.read(&mut start[..1])? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut start[1..])?;
    reader.read_exact(&mut end)?;
    Ok(Some(usize::from_le_bytes(start)..usize::from_le_bytes(end)))
}
