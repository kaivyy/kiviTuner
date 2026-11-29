//! ADX telemetry definition parser, framing synchronizer, 5-mode lookup evaluator,
//! state tracker, and bounded acquisition/display script engine.
//!
//! Pure parsing/analysis logic. No socket, no serial port, no device access.

mod framer;
mod model;
mod parser;
mod script;

#[cfg(test)]
mod tests;

pub use framer::AdxFramer;
pub use model::{
    AdxBitmaskChannel, AdxCommandDef, AdxCommandKind, AdxDashboardDef, AdxDocument, AdxGaugeDef,
    AdxHistogramDef, AdxListViewDef, AdxListViewItem, AdxLookupMode, AdxLookupRow,
    AdxLookupTable, AdxMonitorDef, AdxPortDef, AdxStateCondition, AdxStateDef, AdxStateTracker,
    AdxTroubleCodeEntry, AdxTroubleCodeTable, AdxValueChannel, FrameChecksumType, FramingMode,
};
pub use parser::{auto_link_xdf_to_adx, parse_adx_bytes, parse_adx_xml};
pub use script::AdxScriptEngine;
