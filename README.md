# <img src="docs/app-icon.png" width="40" alt=""> Nihime · 二姫

**Nihime** (二姫, にひめ, 니히메) is the document editor from OpenJTD. Open a Japanese Ichitaro document, check its original pages and revise the text in a separate, editable document. Nihime runs locally with Rust, Iced and [rjtd](https://github.com/OpenJTD/rjtd). The desktop app and WebAssembly version share the editor, layout and PDF code.

![Nihime with the English interface and the sample Japanese letter](docs/editor.png)

## Start writing

1. Edit the sample letter, choose **File → New**, or drop a document on the window.
2. Open **Nihime → Settings…** (니히메 or 二姫 in the localized menus) on macOS or **☰ → Settings** elsewhere to choose [**한국어**](docs/editor-ko.png), **English** or **日本語**. The default follows the system or browser language, with English for unsupported languages. The document text stays as written.
3. For an Ichitaro file, compare **Original** with **Edit** and **Preview**. The original is read-only. The draft brings in the body and the formatting, annotations and objects the importer can match. Press **F8** to inspect the source and navigate the draft.
4. Choose **File → Save**. In the [local writer build](#local-jtd-writer) new documents, text files and Ichitaro templates save to a new JTD. An ODT stays in ODT. The pinned build defaults to ODT for new documents. Use **Save as** for a new destination, **Export PDF** for the pages in the current view or **Export text** for UTF-8 text.

The app works without an account, font service or upload. Documents and undo history live in memory. Save before closing. Use the [keyboard and editing guide](docs/editing.md) for commands, IME checks and file handling.

## What you can edit

![Japanese vertical writing with ruby and horizontal digits](docs/writing-ja.png)

| Area | Controls |
| --- | --- |
| Japanese typography | Horizontal or right-to-left vertical writing, ruby on either side, pairs of horizontal digits in vertical text (縦中横), superscript and subscript |
| Text | IME composition, undo and redo, formatted clipboard, search and replace, special characters, one linked footnote and web links |
| Formatting | Searchable desktop fonts, local TTF/OTF files in the browser, four bundled families, 6–96 pt, bold, italic, underline, text color and paragraph presets |
| Paragraphs | Left, center or right alignment, first-line and hanging indents, paragraph spacing, proportional or fixed line spacing |
| Tables | Merge down, split a merged cell, insert or remove rows and columns, set alignment by cell, insert line breaks in cells, set a fixed line pitch, style borders and hide a shared edge |
| Images | Insert a PNG or JPEG, choose its width, place it inline or over the text and wrap text around it. Use one image per paragraph. |
| Pages | A3, A4, B5, Letter or an imported custom size, independent margins, page breaks, page numbers, first-page suppression, odd and even headers and footers |
| View | Navigator, nonprinting marks, one, two or four pages, fit width or page, 10–400% zoom, narrow-window editing, light, dark and system themes |

Use **Alt+V** for writing direction and Japanese typesetting, **Alt+R** for ruby, **F7** for the paper and **F8** for Navigator. See the [editing guide](docs/editing.md) for details.

## Import and export

- **JTD, JTT and JTTC** stay available in the read-only Original view during the session. The draft is independent. The importer uses rjtd's model and, for supported objects, its page graphics. Precise source fonts, automatic pagination and object placement can differ. Unknown records remain in the original. Keep that file when saving an ODT.
- **Navigator** separates draft headings, annotations and pages from source contents, bookmarks, objects, metadata, original text and sheets. The Text tab preserves source line breaks for copying and TXT export. **Source → Storage** lists the original containers and lets you extract complete streams by directory ID. Stored field values are static. A readable document sheet opens as a separate text draft.
- **Editable imports** include recognized readings, a mapped footnote, supported text and paragraph styles, running text, explicit breaks and matching section sizes. Selected grids, matched PNG and JPEG frames and stored equation characters have bounded import paths. Source drawings and mixed paper sizes can be displayed. Their creation is reserved for development. A hidden grid edge does not imply a merged cell. Equation characters remain text. See [what carries over](docs/editing.md#what-carries-over-from-ichitaro).
- **ODT** stores the draft in standard ODF 1.3 package parts. Other applications may use features outside this subset. A foreign ODT may differ or be rejected. Desktop direct save requires an unchanged file that round-trips through this writer exactly.
- **Experimental JTD save** keeps unchanged files byte for byte. The pinned engine supports matching-length plain text substitutions. The [local writer build](#local-jtd-writer) also saves variable-length text, combined formatting, ruby, supported tables, pictures and page settings. Nihime compares the reopened draft before writing. Cached layouts and metadata can remain. Always retain an original until you have checked your copy in Ichitaro. Unsupported JTD edits stop before writing. See the [development record](docs/development.md) for the excluded features.
- **Export as** offers PDF, UTF-8 text, HTML and Markdown for the active document view, plus PNG or SVG for the current page. When a source is open, diagnostic JSON is also available. Desktop users can additionally choose the original rjtd PDF exporter. Keep diagnostic exports private when working with sensitive files.
- **PDF and print** use physical pages even while the narrow editor reflows the text. PDF search and reading order depend on the document, fonts and reader. The editor has no autosave or crash recovery. HWP, HWPX and password-protected documents are unsupported.

Inputs are limited to 16 MiB per document, 1 MiB of body text and 20,000 paragraphs. A picture is limited to 8 MiB and 16 megapixels. A draft can have up to 1,024 output pages, 64 pictures, 32 megapixels in total and 256 simple shapes. Undo retains up to 128 changes within a 24 MiB history budget.

## Using fonts

Select text or place the caret before typing. Open the family field on the second toolbar row. On desktop, search installed family names and use the arrow keys and Enter. Restart after installing another font. The browser's **Use a font file…** command opens one local TTF or OTF face for this tab. Nothing is uploaded or installed. For a document that uses local fonts, load them before reopening the document.

JTD and ODT store names. A computer without the same fonts can show different line breaks. Nihime uses a bundled face for missing characters. See the [editing guide](docs/editing.md#fonts) for details.

## Build and run

Use a current stable Rust toolchain with edition 2024 support. `Cargo.lock` pins the renderer and the rjtd revision.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/document.jtd
cargo run --locked --release -- --blank
```

### Local JTD writer

To create and revise formatted JTD documents, use the development rjtd workspace with the extended save APIs. Pass the folder containing `crates/rjtd-model`. The helper copies the lockfile into a temporary build directory and overrides the three existing rjtd dependencies for that invocation. Use absolute paths for file arguments.

```sh
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd cargo run --locked -- --blank
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd scripts/build-macos.sh
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd scripts/build-web.sh
```

These packages go in `dist/local-rjtd/`. New documents default to JTD.
Use **File → Save as ODT…** for an ODT or **File → Save as JTD…** while
working in ODT. A template always needs a new destination. Nihime compares
the entire reopened draft before writing and preserves unrelated streams in
an existing JTD. See [JTD saving and its limits](docs/editing.md#saving-a-formatted-jtd)
before replacing a file.

Editing commands on this branch use observed JTD structures. The
[deferred operations](docs/development.md) are tracked separately.
Selecting a local writer does not enable extra editing tools.

### macOS

```sh
./scripts/build-macos.sh
open dist/Nihime.app
```

The script builds for the current architecture and creates `dist/Nihime-macOS.zip`. The app is ad hoc signed for local use. It has no Developer ID signature or Apple notarization. The bundle includes an alternate Open With handler plus Quick Look preview and thumbnail extensions for JTD, JTT and JTTC. Finder registration and extension availability depend on macOS. The build does not set default applications. Some synced folders add Finder metadata. For a strict signature check, unpack the ZIP in an unsynced directory.

### Browser

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version '=0.2.131'
./scripts/build-web.sh
./scripts/preview-web.command
```

Set `WASM_BINDGEN` to use an existing matching CLI. Serve `dist/web` as a static site over HTTP. The preview command starts a Python 3 server bound to a free loopback port and opens the browser. Pass `--no-open` to print the URL only. Stop the preview with Ctrl+C.

### Linux and Windows

Build on the target OS. `./scripts/build-linux.sh` stages a portable tarball with desktop, MIME and icon files. The desktop entry expects `nihime` in PATH. `.\scripts\build-windows.ps1` creates a ZIP. In the extracted Windows folder, `.\FileTypes.ps1 Add` and `.\FileTypes.ps1 Remove` opt into or remove the current user's Open With entry. These scripts do not change the default application. Both platforms require native verification.

## Tests

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown -- -D warnings
node --test tests/web.cjs
```

The browser test expects a built `dist/web`, Node, Playwright and Chromium. For a local writer web build, set `NIHIME_JTD_WRITER=1` and point `OPENJTD_WEB_DIR` at `dist/local-rjtd/web`. Set `CHROMIUM` to select the browser executable. It runs a temporary loopback server, simulates composition, and uses test doubles for the print panel and direct file writes. See [optional local checks](docs/editing.md#optional-local-checks) for document fixtures and Quick Look.

## License and sources

Nihime is licensed under [Apache 2.0](LICENSE). The [mark](assets/mark.svg) and [sample letter](assets/letter.txt) were created for this project. The feature comparison used HOP's public [feature list](https://github.com/golbin/hop/blob/v0.5.6/README.md), [keyboard guide](https://github.com/golbin/hop/blob/v0.5.6/docs/KEYBOARD_SHORTCUTS.md) and public editor screenshot. The implementation uses Iced and rjtd and does not include HOP code or assets.

The four regular faces are bundled under the SIL Open Font License 1.1. Each build includes their notices.

| Family | License |
| --- | --- |
| [BIZ UDPGothic](https://github.com/google/fonts/tree/main/ofl/bizudpgothic) | [OFL](assets/OFL.txt) |
| [BIZ UDPMincho](https://github.com/google/fonts/tree/main/ofl/bizudpmincho) | [OFL](assets/bizudpmincho-OFL.txt) |
| [Gothic A1](https://github.com/google/fonts/tree/main/ofl/gothica1) | [OFL](assets/gothica1-OFL.txt) |
| [Gowun Batang](https://github.com/google/fonts/tree/main/ofl/gowunbatang) | [OFL](assets/gowunbatang-OFL.txt) |
