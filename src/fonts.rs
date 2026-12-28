//! The editor and page renderer share the same face IDs, including the
//! face index inside a collection. Documents only store family names.
use crate::book::Family;
use resvg::usvg::fontdb::{self, Database, ID};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    sync::{Arc, LazyLock},
};
use ttf_parser::Face;

pub static JAPANESE: &[u8] = include_bytes!("../assets/BIZUDPGothic-Regular.ttf");
pub static KOREAN: &[u8] = include_bytes!("../assets/GothicA1-Regular.ttf");
static MINCHO: &[u8] = include_bytes!("../assets/BIZUDPMincho-Regular.ttf");
static BATANG: &[u8] = include_bytes!("../assets/GowunBatang-Regular.ttf");
static EMBEDDED: [&[u8]; 4] = [JAPANESE, MINCHO, KOREAN, BATANG];
static FACES: LazyLock<[Face<'static>; 4]> =
    LazyLock::new(|| EMBEDDED.map(|data| Face::parse(data, 0).expect("embedded font")));

/// Process-local index. It is never serialized.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct Installed(usize);

struct Entry {
    name: String,
    id: ID,
    search: String,
}

struct Catalog {
    db: Arc<Database>,
    entries: Vec<Entry>,
    aliases: HashMap<String, Family>,
    embedded: [ID; 4],
}

fn searchable(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn usable(name: &str) -> bool {
    !name.starts_with(['.', '@'])
        && !name.contains(['"', '\'', '\\', ',', ';', '<', '>', '{', '}'])
        && !name.chars().any(char::is_control)
        && name.trim() == name
        && name.chars().any(char::is_alphanumeric)
        && (2..=80).contains(&name.encode_utf16().count())
        && !name.eq_ignore_ascii_case("LastResort")
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut db = Database::new();
    let embedded =
        EMBEDDED.map(|bytes| db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)))[0]);
    let mut aliases = HashMap::new();
    for (family, id) in Family::ALL.into_iter().zip(embedded) {
        aliases.insert(family.name().to_lowercase(), family);
        for (name, _) in &db.face(id).expect("embedded face").families {
            aliases.insert(name.to_lowercase(), family);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    db.load_system_fonts();

    // Prefer an upright regular face. The editor applies emphasis separately.
    let mut choices = BTreeMap::new();
    for info in db.faces() {
        let Some((name, _)) = info.families.first() else {
            continue;
        };
        let key = name.to_lowercase();
        if !usable(name) || aliases.contains_key(&key) {
            continue;
        }
        let score = (
            info.style != fontdb::Style::Normal,
            info.stretch != fontdb::Stretch::Normal,
            info.weight.0.abs_diff(400),
            &info.post_script_name,
        );
        let choice = choices.entry(key).or_insert((score, info));
        if score < choice.0 {
            *choice = (score, info);
        }
    }
    let mut entries = Vec::with_capacity(choices.len());
    for (key, (_, info)) in choices {
        let name = info.families[0].0.clone();
        let family = Family::Installed(Installed(entries.len()));
        aliases.insert(key, family);
        let mut search = searchable(&name);
        for (local, _) in info.families.iter().skip(1) {
            if usable(local) {
                aliases.entry(local.to_lowercase()).or_insert(family);
                search.push('\n');
                search.push_str(&searchable(local));
            }
        }
        entries.push(Entry {
            name,
            id: info.id,
            search,
        });
    }
    Catalog {
        db: Arc::new(db),
        entries,
        aliases,
        embedded,
    }
});

#[cfg(target_arch = "wasm32")]
mod session;
#[cfg(target_arch = "wasm32")]
pub use session::load_font;

fn entries() -> impl Iterator<Item = &'static Entry> {
    let entries = CATALOG.entries.iter();
    #[cfg(target_arch = "wasm32")]
    let entries = entries.chain(session::fonts().map(|f| &f.entry));
    entries
}

fn entry(index: usize) -> &'static Entry {
    #[cfg(target_arch = "wasm32")]
    if index >= CATALOG.entries.len() {
        return &session::fonts()
            .nth(index - CATALOG.entries.len())
            .expect("registered web font")
            .entry;
    }
    &CATALOG.entries[index]
}

pub(crate) fn database() -> Arc<Database> {
    #[cfg(target_arch = "wasm32")]
    if let Some(last) = session::fonts().last() {
        return last.db.clone();
    }
    CATALOG.db.clone()
}

fn measure(face: &Face<'_>, c: char) -> Option<f32> {
    let glyph = face.glyph_index(c)?;
    Some(f32::from(face.glyph_hor_advance(glyph)?) / f32::from(face.units_per_em()))
}

thread_local! {
    // Bound repeated file mappings for long paragraphs and scrolling. No
    // leaked buffers or copies of an entire system collection per family.
    static WIDTHS: RefCell<HashMap<(Installed, char), Option<f32>>> = RefCell::new(HashMap::new());
}

impl Family {
    pub const ALL: [Self; 4] = [Self::Sans, Self::Serif, Self::Korean, Self::Batang];

    pub fn named(name: &str) -> Option<Self> {
        let key = name.trim().to_lowercase();
        #[cfg(target_arch = "wasm32")]
        for (i, face) in session::fonts().enumerate() {
            if face.entry.name.to_lowercase() == key {
                return Some(Self::Installed(Installed(CATALOG.entries.len() + i)));
            }
        }
        CATALOG.aliases.get(&key).copied()
    }
    pub fn matching(query: &str) -> impl Iterator<Item = Self> {
        let query = searchable(query);
        let filter = query.clone();
        Self::ALL
            .into_iter()
            .filter(move |f| searchable(f.name()).contains(&filter))
            .chain(entries().enumerate().filter_map(move |(i, e)| {
                e.search
                    .contains(&query)
                    .then_some(Self::Installed(Installed(i)))
            }))
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Sans => "BIZ UDPGothic",
            Self::Serif => "BIZ UDPMincho",
            Self::Korean => "Gothic A1",
            Self::Batang => "Gowun Batang",
            Self::Installed(Installed(i)) => &entry(i).name,
        }
    }
    fn bundled(self) -> Option<usize> {
        Self::ALL.iter().position(|f| *f == self)
    }
    pub(crate) fn id(self) -> ID {
        match self {
            Self::Installed(Installed(i)) => entry(i).id,
            _ => CATALOG.embedded[self.bundled().unwrap()],
        }
    }
    fn width(self, c: char) -> Option<f32> {
        if let Self::Installed(index) = self {
            return WIDTHS.with_borrow_mut(|cache| {
                if cache.len() >= 32768 {
                    cache.clear();
                }
                *cache.entry((index, c)).or_insert_with(|| {
                    database()
                        .with_face_data(self.id(), |data, i| {
                            measure(&Face::parse(data, i).ok()?, c)
                        })
                        .flatten()
                })
            });
        }
        measure(&FACES[self.bundled().unwrap()], c)
    }
    pub fn for_char(self, c: char) -> Self {
        if self.width(c).is_some() {
            return self;
        }
        let fallback = match self {
            Self::Sans => Self::Korean,
            Self::Korean | Self::Installed(_) => Self::Sans,
            Self::Serif => Self::Batang,
            Self::Batang => Self::Serif,
        };
        if fallback.width(c).is_some() {
            return fallback;
        }
        Self::ALL
            .into_iter()
            .find(|f| f.width(c).is_some())
            .unwrap_or(fallback)
    }
    pub fn advance(self, c: char, size: f32) -> f32 {
        self.width(c).unwrap_or(1.) * size
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "requires installed desktop fonts"]
    fn installed_names_metrics_and_fallbacks() {
        let installed: Vec<_> = Family::matching("")
            .filter(|f| matches!(f, Family::Installed(_)))
            .collect();
        eprintln!(
            "{} system families, {} faces",
            installed.len(),
            CATALOG.db.faces().count() - 4
        );
        assert!(!installed.is_empty());
        for face in &installed {
            assert_eq!(Family::named(face.name()), Some(*face));
        }
        let family = Family::matching("menlo")
            .next()
            .or_else(|| {
                installed
                    .iter()
                    .copied()
                    .find(|f| f.width('M').is_some() && f.width('한').is_none())
            })
            .unwrap();
        assert!(family.advance('M', 12.) > 0.);
        assert_eq!(family.for_char('M'), family);
        assert_eq!(family.for_char('한'), Family::Korean);
        let matches = Family::matching(&family.name().to_uppercase()).collect::<Vec<_>>();
        assert!(matches.contains(&family));
        assert!(Family::named("No such font ____").is_none());
    }
    #[test]
    #[cfg(all(nihime_jtd_writer, not(target_arch = "wasm32")))]
    #[ignore = "requires desktop fonts and the local rjtd writer"]
    fn every_displayed_family_survives_the_jtd_name_table() {
        use rjtd_model::{Document, JtdFontEdit, parse_document};
        let names = Family::matching("").map(Family::name).collect::<Vec<_>>();
        let limit = crate::document::MAX_FILE;
        let original = Document::create_plain_jtd(&"a".repeat(names.len()), limit).unwrap();
        let doc = parse_document(&original).unwrap();
        let edits: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, &family)| JtdFontEdit {
                unit_start: 16 + i,
                expected: "a",
                family,
            })
            .collect();
        let copy = doc.prepare_original_font_edits(&edits, limit).unwrap();
        let loaded = parse_document(&copy).unwrap();
        let runs = loaded.text_font_runs();
        assert_eq!(names.len(), runs.len());
        assert!(names.iter().copied().eq(runs.iter().map(|r| r.1)));
        eprintln!("{} named families in {} bytes", names.len(), copy.len());
    }
    #[test]
    fn all_faces_have_names_and_cover_the_editor_languages() {
        for family in Family::ALL {
            let names = FACES[family.bundled().unwrap()]
                .names()
                .into_iter()
                .filter(|n| n.name_id == 1 || n.name_id == 16)
                .filter_map(|n| n.to_string())
                .collect::<Vec<_>>();
            assert!(
                names.iter().any(|s| s == family.name()),
                "{family:?} {names:?}"
            );
            for c in "한국어 글꼴 뷰어 쪽 日本語 ひらがな Contents".chars() {
                assert!(family.for_char(c).width(c).is_some(), "{family:?} {c}");
            }
        }
    }
}
