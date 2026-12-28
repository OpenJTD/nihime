//! Web fonts are explicit file selections. Keep names and face IDs stable
//! for the lifetime of the tab, including undo snapshots. Clones of fontdb
//! share the immutable font data via Arc.
use super::*;
use crate::locale::{Problem, Result};
use std::sync::OnceLock;

pub(super) struct SessionFont {
    pub entry: Entry,
    pub db: Arc<Database>,
    total: usize,
}

static FONTS: [OnceLock<SessionFont>; 16] = [const { OnceLock::new() }; 16];

pub(super) fn fonts() -> impl Iterator<Item = &'static SessionFont> {
    FONTS.iter().map_while(OnceLock::get)
}

pub fn load_font(data: Vec<u8>) -> Result<Family> {
    let total = fonts()
        .last()
        .map_or(0, |f| f.total)
        .saturating_add(data.len());
    // One sfnt face per pick. Never parse a collection supplied as a TTF.
    if data.len() > crate::document::MAX_FILE || total > 64 * 1024 * 1024 {
        return Err(Problem::FontLimit);
    }
    if !matches!(data.get(..4), Some(b"OTTO" | b"\x00\x01\x00\x00" | b"true")) {
        return Err(Problem::Font);
    }
    let face = Face::parse(&data, 0).map_err(|_| Problem::Font)?;
    let tables = face.tables();
    if tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none() {
        return Err(Problem::Font);
    }
    let mut db = database();
    let ids = Arc::make_mut(&mut db).load_font_source(fontdb::Source::Binary(Arc::new(data)));
    let [id] = ids.as_slice() else {
        return Err(Problem::Font);
    };
    let (name, _) = db
        .face(*id)
        .and_then(|f| f.families.first())
        .ok_or(Problem::Font)?;
    if !usable(name) {
        return Err(Problem::Font);
    }
    if let Some(family) = Family::named(name) {
        return Ok(family);
    }
    let index = fonts().count();
    let entry = Entry {
        name: name.clone(),
        id: *id,
        search: searchable(name),
    };
    FONTS
        .get(index)
        .ok_or(Problem::FontLimit)?
        .set(SessionFont { entry, db, total })
        .map_err(|_| Problem::FontLimit)?;
    Ok(Family::Installed(Installed(CATALOG.entries.len() + index)))
}
