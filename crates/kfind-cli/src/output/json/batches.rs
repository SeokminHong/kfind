use std::fs::File;
use std::io::{self, BufWriter, Seek, Write};
use std::path::Path;

use kfind_query::QueryPlan;
use kfind_search::SearchLine;
use serde::Serialize;

use super::{JsonLine, OutputError, json_alternatives, json_spans, write_json_value};
use crate::output::text::scalar_column;

#[derive(Default)]
pub(crate) struct MatchBatches {
    first_start: Option<usize>,
    spans: Option<BufWriter<File>>,
    alternatives: Option<BufWriter<File>>,
}

impl MatchBatches {
    pub(crate) fn append(
        &mut self,
        line: &SearchLine,
        plan: &QueryPlan,
    ) -> Result<(), OutputError> {
        if self.first_start.is_none() {
            self.first_start = line.matches.first().map(|matched| matched.span.start);
        }
        append_items(&mut self.spans, json_spans(line, plan))?;
        append_items(&mut self.alternatives, json_alternatives(line, plan))
    }

    pub(crate) fn finish(
        mut self,
        writer: &mut impl Write,
        path: &Path,
        line: &SearchLine,
        plan: &QueryPlan,
        include_column: bool,
    ) -> Result<(), OutputError> {
        self.append(line, plan)?;
        let mut value = JsonLine::new(path, line, plan, false).map_err(OutputError::Io)?;
        if include_column && let Some(start) = self.first_start {
            value.header.column = scalar_column(line, start).map_err(OutputError::Io)?;
        }
        let mut header = serde_json::to_vec(&value.header).map_err(OutputError::Json)?;
        header.pop();
        writer.write_all(&header).map_err(OutputError::Io)?;
        writer.write_all(b",\"text\":").map_err(OutputError::Io)?;
        write_json_value(&mut *writer, &value.text.text)?;
        if let Some(base64) = value.text.text_base64 {
            writer
                .write_all(b",\"text_base64\":")
                .map_err(OutputError::Io)?;
            write_json_value(&mut *writer, &base64)?;
            writer
                .write_all(b",\"encoding\":\"bytes\"")
                .map_err(OutputError::Io)?;
        }
        write_array(writer, b",\"spans\":[", self.spans).map_err(OutputError::Io)?;
        write_array(writer, b",\"alternate_analyses\":[", self.alternatives)
            .map_err(OutputError::Io)?;
        writeln!(
            writer,
            ",\"offset_unit\":\"{}\",\"absolute_byte_offset\":{}}}",
            value.offset_unit, value.absolute_byte_offset
        )
        .map_err(OutputError::Io)
    }
}

fn append_items(
    spool: &mut Option<BufWriter<File>>,
    items: impl IntoIterator<Item = impl Serialize>,
) -> Result<(), OutputError> {
    for item in items {
        let writer = if let Some(writer) = spool {
            writer.write_all(b",").map_err(OutputError::Io)?;
            writer
        } else {
            spool.insert(BufWriter::new(
                tempfile::tempfile().map_err(OutputError::Io)?,
            ))
        };
        write_json_value(writer, &item)?;
    }
    Ok(())
}

fn write_array(
    writer: &mut impl Write,
    field: &[u8],
    spool: Option<BufWriter<File>>,
) -> io::Result<()> {
    if let Some(spool) = spool {
        let mut file = spool.into_inner().map_err(|error| error.into_error())?;
        file.rewind()?;
        writer.write_all(field)?;
        io::copy(&mut file, writer)?;
        writer.write_all(b"]")?;
    }
    Ok(())
}
