use std::ops::{ControlFlow, Range};

use kfind::{InputFormat, SourceMapping};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::output::Utf16Offsets;

#[wasm_bindgen(typescript_custom_section)]
const REGION_TYPES: &str = r#"
export interface SourceMapping {
  readonly logical: Span;
  readonly source: Span;
  readonly verbatim: boolean;
}
export interface LogicalRegion {
  readonly text: string;
  readonly mappings: readonly SourceMapping[];
}
"#;

#[wasm_bindgen(js_name = structuredRegions, unchecked_return_type = "readonly LogicalRegion[]")]
pub fn structured_regions(
    text: &str,
    #[wasm_bindgen(unchecked_param_type = "InputFormat")] format: &str,
) -> Result<JsValue, JsError> {
    let format = format
        .parse::<InputFormat>()
        .map_err(|error| JsError::new(&error.to_string()))?;
    let regions = regions(text, format).map_err(|error| JsError::new(&error))?;
    serde_wasm_bindgen::to_value(&regions).map_err(|error| JsError::new(&error.to_string()))
}

#[derive(Serialize)]
struct Region {
    text: String,
    mappings: Vec<SourceMappingOutput>,
}

#[derive(Serialize)]
struct SourceMappingOutput {
    logical: Range<usize>,
    source: Range<usize>,
    verbatim: bool,
}

fn regions(text: &str, format: InputFormat) -> Result<Vec<Region>, String> {
    let mut regions = Vec::new();
    let _: ControlFlow<()> = format.visit(text, |region| {
        regions.push((
            region.text().to_owned(),
            region.mappings().collect::<Vec<_>>(),
        ));
        ControlFlow::Continue(())
    });
    let physical = Utf16Offsets::from_byte_offsets(
        text,
        regions
            .iter()
            .flat_map(|(_, mappings)| mappings.iter())
            .flat_map(|mapping| [mapping.source.start, mapping.source.end])
            .collect(),
    )?;
    regions
        .into_iter()
        .map(|(text, mappings)| {
            let logical = Utf16Offsets::from_byte_offsets(
                &text,
                mappings
                    .iter()
                    .flat_map(|mapping| [mapping.logical.start, mapping.logical.end])
                    .collect(),
            )?;
            let mappings = mappings
                .into_iter()
                .map(
                    |SourceMapping {
                         logical: target,
                         source,
                         verbatim,
                     }| {
                        Ok(SourceMappingOutput {
                            logical: logical.get(target.start)?..logical.get(target.end)?,
                            source: physical.get(source.start)?..physical.get(source.end)?,
                            verbatim,
                        })
                    },
                )
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Region { text, mappings })
        })
        .collect()
}
