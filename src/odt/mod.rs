//! OpenDocument Text. The editable content is standard ODF XML. No source
//! containers or hidden copy of the imported text are carried into a new file.
mod read;
mod write;
pub use read::decode;
pub use write::encode;
const MIME: &str = "application/vnd.oasis.opendocument.text";
// Allow markup and escaping while bounding each inflated ZIP member.
const MAX_XML: usize = 4 * crate::document::MAX_TEXT;

#[cfg(test)]
mod tests;
