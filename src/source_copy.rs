//! A JTD save retains the complete container, including unrecognized streams.
//! Change only supported body, formatting and layout records. Require a complete
//! reopen of the edited projection before handing bytes to the platform.
use crate::{
    book::Book,
    document::{DocumentFile, MAX_FILE},
    locale::{Problem, Result},
};
use Problem::SourceCopy as Unsupported;
use rjtd_core::container::{CfbDirectoryEntryKind, patch_cfb_stream_by_id_with_limit};
use rjtd_model::{Block, Document, DocumentTextFlowKind, Inline};

fn plain(c: char) -> bool {
    c.is_alphanumeric()
        || c.is_ascii_graphic()
        || matches!(
            c,
            ' ' | '　' | '、' | '。' | '！' | '？' | '・' | '「' | '」' | '（' | '）' | '〜' | 'ー'
        )
}

// Resolve edits by UTF-16 position, never by searching for matching words.
// The model can expose a literal several times, for instance in a field cache.
fn patch(doc: &Document, text: &str) -> Result<Vec<u8>> {
    let [source] = doc.source_containers() else {
        return Err(Unsupported);
    };
    let flow = doc
        .document_text_flow()
        .filter(|v| v.source() == "/DocumentText")
        .ok_or(Unsupported)?;
    let entries = source.directory_entries().map_err(|_| Unsupported)?;
    if entries.iter().any(|e| e.path() == Some("/JSCompDocument")) {
        return Err(Unsupported);
    }
    let mut bodies = entries.iter().filter(|e| e.path() == Some("/DocumentText"));
    let body = bodies
        .next()
        .filter(|e| e.kind() == CfbDirectoryEntryKind::Stream)
        .ok_or(Unsupported)?;
    if bodies.next().is_some() {
        return Err(Unsupported);
    }
    let stream = source
        .read_stream_with_limit(body.id(), MAX_FILE)
        .map_err(|_| Unsupported)?;
    if !stream.is_complete() {
        return Err(Unsupported);
    }
    let mut patched = stream.bytes().to_vec();
    let mut edited = text.chars().filter(|&c| c != '\u{fffc}').chain(['\n']);
    for block in doc.blocks() {
        let Block::Paragraph(p) = block else { continue };
        for inline in p.inlines() {
            let (old, span) = match inline {
                Inline::Text(t) => (t.text(), t.source_span()),
                Inline::Ruby(r) => (r.base_text(), None),
                Inline::Unknown(_) => continue,
            };
            let mut units = 0;
            for a in old.chars() {
                let b = edited.next().ok_or(Unsupported)?;
                if a != b {
                    if !plain(a) || !plain(b) || a.len_utf16() != b.len_utf16() {
                        return Err(Unsupported);
                    }
                    let s = span.ok_or(Unsupported)?;
                    let start = s.unit_start().checked_add(units).ok_or(Unsupported)?;
                    let end = start.checked_add(a.len_utf16()).ok_or(Unsupported)?;
                    if end > s.unit_end() {
                        return Err(Unsupported);
                    }
                    let i = flow.events().partition_point(|e| e.unit_end() <= start);
                    flow.events()
                        .get(i)
                        .filter(|e| {
                            e.kind() == DocumentTextFlowKind::Text
                                && e.unit_start() <= start
                                && end <= e.unit_end()
                        })
                        .ok_or(Unsupported)?;
                    let from = start.checked_mul(2).ok_or(Unsupported)?;
                    let to = end.checked_mul(2).ok_or(Unsupported)?;
                    let bytes = patched.get_mut(from..to).ok_or(Unsupported)?;
                    if !bytes.iter().copied().eq(a
                        .encode_utf16(&mut [0; 2])
                        .iter()
                        .flat_map(|v| v.to_be_bytes()))
                    {
                        return Err(Unsupported);
                    }
                    for (byte, new) in bytes.iter_mut().zip(
                        b.encode_utf16(&mut [0; 2])
                            .iter()
                            .flat_map(|v| v.to_be_bytes()),
                    ) {
                        *byte = new;
                    }
                }
                units += a.len_utf16();
            }
        }
        if edited.next() != Some('\n') {
            return Err(Unsupported);
        }
    }
    if edited.next().is_some() || stream.bytes() == patched {
        return Err(Unsupported);
    }
    // A single guarded write validates the sector chain, stream identity,
    // overlap with other entries and all expected bytes before publishing.
    patch_cfb_stream_by_id_with_limit(
        source.bytes(),
        body.id(),
        0,
        stream.bytes(),
        &patched,
        MAX_FILE,
    )
    .map(|p| p.into_bytes())
    .map_err(|_| Unsupported)
}

mod profile;
pub use profile::unsupported_creation;
#[cfg(nihime_jtd_writer)]
mod writer;
#[cfg(nihime_jtd_writer)]
pub(crate) use writer::matches_compact_source;
#[cfg(nihime_jtd_writer)]
pub use writer::{create_jtd, encode, save_issue};

#[cfg(not(nihime_jtd_writer))]
pub fn encode(file: &DocumentFile, book: &Book) -> Result<Vec<u8>> {
    if !file.jtd_source {
        return Err(Unsupported);
    }
    let core = file.original.as_ref().ok_or(Unsupported)?;
    let doc = core.document();
    let source = doc.source_containers().first().ok_or(Unsupported)?;
    let original = crate::document::project(core)?;
    if original == *book {
        return Ok(source.bytes().to_vec());
    }
    if original.text == book.text {
        return Err(Problem::JtdFormat);
    }
    if original.text.encode_utf16().count() != book.text.encode_utf16().count() {
        return Err(Problem::JtdLength);
    }
    let result = patch(doc, &book.text)?;
    let (file, reopened) =
        DocumentFile::decode("verify.jtd".into(), &result).map_err(|_| Unsupported)?;
    if reopened.text != book.text {
        return Err(Unsupported);
    }
    if reopened != *book {
        return Err(Problem::JtdFormat);
    }
    if file
        .original
        .as_ref()
        .is_none_or(|new| new.page_count() != core.page_count())
    {
        return Err(Unsupported);
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires OPENJTD_SAMPLE, an original JTD file"]
    fn source_copy_reopens_and_rejects_unrepresentable_edits() {
        let path = std::env::var("OPENJTD_SAMPLE").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (file, mut book) = DocumentFile::decode(path, &bytes).unwrap();
        assert_eq!(encode(&file, &book).unwrap(), bytes);
        let (template, _) = DocumentFile::decode("test.jtt".into(), &bytes).unwrap();
        assert_eq!(encode(&template, &book), Err(Unsupported));
        if !book.text.contains("WQ-1234-TA") {
            return;
        }
        book.text = book.text.replacen("WQ-1234-TA", "KR-6789-JP", 1);
        let copy = encode(&file, &book).unwrap();
        let (_, reopened) = DocumentFile::decode("new.jtd".into(), &copy).unwrap();
        assert_eq!(book, reopened);
        assert_eq!(bytes.len(), copy.len());
        assert_eq!(
            std::fs::read(std::env::var_os("OPENJTD_SAMPLE").unwrap()).unwrap(),
            bytes
        );
        book.runs[0].style.bold = true;
        #[cfg(nihime_jtd_writer)]
        assert!(encode(&file, &book).is_ok());
        #[cfg(not(nihime_jtd_writer))]
        assert_eq!(encode(&file, &book), Err(Problem::JtdFormat));
        book.runs[0].style.bold = false;
        book.text.push('旅');
        #[cfg(not(nihime_jtd_writer))]
        assert_eq!(encode(&file, &book), Err(Problem::JtdLength));
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn real_containers_reopen_with_source_and_unicode_intact() {
        let dir = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
        let mut total = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().is_none_or(|e| e != "jtd") {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let name = p.file_name().unwrap().to_str().unwrap();
            let (file, book) = DocumentFile::decode(name.into(), &bytes).unwrap();
            assert!(encode(&file, &book).unwrap() == bytes, "{name}");
            total += 1;
        }
        assert!(total > 0);
        let bytes = std::fs::read(dir.join("plain-body-font14.jtd")).unwrap();
        let (file, b) = DocumentFile::decode("Japanese.jtd".into(), &bytes).unwrap();
        let mut d = crate::draft::Draft::from_book(b);
        for replacement in ["한", "京", "漢"] {
            let (pos, c) = d
                .text()
                .char_indices()
                .find(|(_, c)| {
                    !c.is_ascii() && c.is_alphanumeric() && *c != '한' && *c != '京' && *c != '漢'
                })
                .unwrap();
            d.select(pos, pos + c.len_utf8());
            d.replace(replacement).unwrap();
        }
        let copy = encode(&file, d.book()).unwrap();
        let (next, again) = DocumentFile::decode("again.jtd".into(), &copy).unwrap();
        assert_eq!(&again, d.book());
        assert!(encode(&next, &again).unwrap() == copy);
        assert_eq!(copy.len(), bytes.len());
        assert!((1..=6).contains(&copy.iter().zip(&bytes).filter(|(a, b)| a != b).count()));
        assert_eq!(
            file.original
                .as_ref()
                .unwrap()
                .document()
                .source_containers()[0]
                .bytes(),
            bytes
        );
    }
}
