# Editing in Nihime

## The workspace

The filename appears in the window title or browser tab. macOS uses the system menu bar. On Windows, Linux and the web, open **☰** for the menu. Use the first toolbar for opening, saving, printing, inserting content and switching views. In Edit mode the second toolbar shows text and paragraph formatting. Selecting a picture replaces these controls with sizing, alignment and placement controls. Hover over an icon to see its name. Use **View → Toolbar** to hide or restore both rows. When both rows are hidden, the ☰ button moves to the status bar on platforms without the macOS menu bar.

Automatic zoom can enlarge a single page to 120%. Choose **Mod+0** for 100%. The four corner marks show the text margins on the full editing page. They disappear in preview and never print.

### Settings

Choose **Nihime → Settings…** (니히메 or 二姫 in the localized menus) on macOS or **☰ → Settings** elsewhere. **System language** follows your operating system or browser. Korean, English and Japanese are supported. If the system reports another language or no language, the editor uses English. Choose a particular language to keep it across launches, or choose **System language** again to resume automatic selection. Earlier versions stored a specific language even when a different preference changed. Those saved languages remain selected until you change them.

The [Settings dialog shown in Korean](settings-ko.png) groups language and theme controls. Changes take effect immediately. They leave the document text, formatting and selection intact.

## Fonts

On desktop, select a passage and open the font family field. Enter part of a family name, including localized names supplied by the font. Spaces and hyphens are optional. Arrow keys and Enter apply a family. Escape keeps the selection unchanged. Without a selection, the choice affects newly typed text. Each family uses its regular upright face where available. Restart after adding or removing system fonts.

In a browser, choose **Use a font file…** at the bottom of the list. Pick an individual TTF or OTF file. The tab accepts up to 16 families, at most 16 MiB per file and 64 MiB in total. Collections are supported by the desktop inventory only. The browser clears local faces when the page closes or reloads. Load matching fonts in a blank document before opening a file that needs them.

JTD and ODT store a family name without the font program or its path. Keep the same fonts available on other machines for consistent layout. Missing characters use a bundled font where possible.

## Opening and saving

In the browser, you can drop a file while the editor is starting. A newer selection replaces a pending read. Press Escape to cancel that read. If the editor cannot load, choose **Retry** or drop another file.

The opening senryu, 一姫二太郎, is editable. Only the signature 御眞 carries a ruby reading (みこと). Choose **File → New** for a blank page. **Open** accepts an Ichitaro document, a supported ODT or UTF-8 text. You can also drop a file on the page. Dropping a PNG or JPEG inserts a picture in Edit mode.

In an Ichitaro session, **Original** renders the imported document. **Edit** and **Preview** share the layout of your draft. When Nihime can match the text to its saved positions, it keeps the original paper size, blank sheets and line placement. Changes to the paragraph structure or text that no longer fits can cause the draft to reflow. The first **Save** of an opened JTD asks for confirmation. **Save as** requires a fresh JTD destination. A successful save binds that destination for later direct saves in this session. An unchanged document can be copied byte for byte. After a successful JTD write, Original shows the saved file and Undo can still restore the previous text.

For a document with two pages on each sheet, the page indicator shows both page numbers. For example, **1–2 / 5** means the first two of five pages are visible on one sheet. Click the indicator or press **Alt+G** to go to a page. In vertical writing, the first page is on the right. A PDF of this example contains three sheets.

The opening sample starts as **一姫二太郎.jtd**. New documents also default to JTD. Preserve a copy until you have verified the result in Ichitaro.

Choose **Save as ODT** to switch the working file to ODT. The session keeps its original view after that save. Reopening the ODT later only opens the draft. Keep the JTD separately if you need to compare or export the source again.

A dot next to the name marks unsaved edits. When replacing the document, choose Save, Discard or Cancel. Exporting a PDF, text file or experimental JTD copy leaves this state intact. If a direct save encounters a file that changed on disk, use **Save as** with a different name and compare both versions.

- On desktop, a direct save checks that the original JTD or ODT bytes still match. Before replacing a JTD, Nihime saves the previous bytes beside it as `filename.jtd.bak` or a numbered backup. If the backup fails, the write stops. Recent files store up to ten paths in the local preferences file. **File → Recent files** can clear this list.
- On the web, a JTD save first requests a new file through the browser picker. Later direct saves check the destination without creating desktop backups. When the picker is unavailable, downloading a JTD leaves the draft marked as modified. For ODT, **Save** starts a download unless a destination has been chosen through a supported file picker. **Save as** requests that picker in a secure context, or asks for a filename and downloads a copy. An explicitly chosen handle stays in memory for that document. The editor checks its contents again before writing. Confirm downloaded files in the browser, which can cancel or rename a download after it starts. Web recents hold up to eight in-memory documents, with a 32 MiB combined limit.
- Web preferences use local storage for the current origin. The local preview script can choose a different port on each launch. The desktop app stores settings in `OpenJTD/preferences.json` under Application Support on macOS, APPDATA on Windows or the XDG configuration directory on Linux.
- The macOS print panel receives a PDF. Other desktop builds ask the default browser to print a temporary local HTML document. The web app passes a temporary document with page images to the browser's print dialog. Check paper size, margins and scaling in the dialog.

## Large documents

Nihime accepts files up to 512 MiB and up to 32 MiB of UTF-8 body text. These are upper bounds. A file can still exceed the memory available for editing, especially in a browser. JTD saving also depends on which structures the writer supports.

The editor budgets memory for paragraphs, pages and caret positions. For images, it estimates the decoded size at four bytes per pixel, up to 256 MiB per image and 512 MiB across all placements. A small JPEG can take much more space when decoded. Reduce the pixel dimensions if an image is too large.

Undo history keeps up to 128 changes within a 24 MiB budget, retaining the latest undo even if that snapshot alone exceeds the budget. Archive expansion, individual export buffers and Finder previews have separate safeguards.

## Saving a formatted JTD

Use **Save** on a new document, a UTF-8 text file or a JTD. For JTT and JTTC templates, the confirmation describes a **new** JTD based on the editable content. The new JTD does not carry over unrecognized template objects or the setting that places two pages on one sheet. Nihime warns you when it recognizes this setting. The source path is never used as the destination. When working in ODT, choose **File → Save as JTD…** to create a JTD. Later saves use the chosen file. Nihime reopens the bytes in memory and compares the text, character runs, paragraphs, page settings, annotations and objects with the draft. If they differ, it stops before replacing the file. An ODT save is a separate, explicit action.

| Area | What the JTD writer handles |
| --- | --- |
| Characters | Installed or bundled family by name, size, color, bold, italic, underline and super- or subscript in combination. |
| Paragraphs | Left, center and right alignment, first-line and hanging indents, space after a paragraph, fixed and proportional line spacing. |
| Japanese text | Vertical writing, readings on either side of the base text and a horizontal pair of ASCII digits in a vertical line. |
| Paper and pages | Paper size, orientation, margins, page breaks, plain headers and footers, odd and even variants, cover suppression and page numbers. A measured line plan supplies automatic wraps for supported documents. |
| Tables | Rectangular grids, cell text and alignment, vertical merges, cell line breaks and fixed line spacing. One pen per grid with individual edges and shared borders. |
| Pictures | PNG and JPEG in supported frames, display width, inline placement, placement over text and wrapping. Use one picture per paragraph. |
| Notes | Insert a single `*1` footnote or change a recognized single note. |
| Links and fields | Web links with stored labels and recognized page-number caches. Field values stay as saved. Hidden properties can prevent removing a link. |

The available operations depend on the source. A document that can be reproduced byte for byte by the writer opens in **Edit**. **Original** uses a separate, read-only layout of the saved content. Other JTD files open in **Original**. The writer retains their unrelated streams and can refuse structural changes to preserve unrecognized records. Existing CFB files with different controls, mixed sections or cached text may support a smaller set of edits. Stored preview images and search data can stay out of date.

If Ichitaro Viewer cannot open a file created by Nihime 0.0.1, keep the file and try opening it in Nihime. **Save as** without an edit can copy the original bytes unchanged. For a supported document, make a text correction, save to a new JTD and check that copy in the viewer before relying on it.

The [development record](development.md) lists features outside the observed JTD structures. Existing drawings, sections and other protected data can remain visible. A successful preview or ODT export does not prove that a JTD save will succeed.

### Merging cells

Place the caret in a cell and choose **Table → Merge down**. Text moves into the upper cell. Tab skips covered cells. **Unmerge cells** restores the grid and leaves the combined text in the first cell. Use Undo to restore each cell's previous contents. **Toggle lower edge** changes only the border. A missing line alone never creates a merge.

## Japanese typesetting

![A vertical Japanese letter in the editor](writing-ja.png)

1. Choose **Edit**. Open **Writing direction** with **Alt+V** or the writing icon in the first toolbar. Choose **Vertical** to flow from the top of the right column down, then to the next column on the left. The cursor follows that direction. Use **F7** to change the physical paper orientation independently.
2. Select **京都**, press **Alt+R** and enter **きょうと**. Put the reading above or below horizontal text, or on the right or left of vertical text. Place the caret in an existing reading to revise it. Clear the field to remove it. Replacing the base text clears its old reading.
3. Select the two ASCII digits **12** in a vertical paragraph and press **Alt+Shift+T**. Select the pair again and repeat the command to remove the group. Remove these groups before switching to horizontal writing.
4. Choose a percentage or a fixed millimeter value under **Line spacing** for a regular paragraph. In a table use a fixed value. The editor allows room for large glyphs and for ruby.
5. Use **Mod+Alt+F** for one footnote and **Mod+K** for a web link. A footnote gets a `*1` reference in the text. Return to that reference to edit the note or clear it. Hyperlinks accept HTTP and HTTPS addresses. The editor keeps the label and target without following the link.

Use **F7** for the document's paper size, orientation, margins, headers and footers, page numbering, an even-page variant or hiding the first page's running text. Enable separate margins to set each edge.

## What carries over from Ichitaro

Press **F8** to open **Navigator**. Left and right switch tabs. Use the arrow keys to choose a row, Enter to use it and Escape to close the panel.

| Tab | What you can do |
| --- | --- |
| Draft | Select a heading, ruby base, footnote reference, field, table or picture. View imported drawings and jump to a page. |
| Contents | Inspect saved table-of-contents labels and bookmark names. Jump to an original page when the label identifies an available page. |
| Objects | Inspect recognized objects. Insert stored text, a field value, an equation's characters or a supported embedded picture into the draft. |
| Source | Compare saved and rendered page counts, paper, sections, fonts, spacing and unresolved items. Candidate properties can be approximate. Open **Storage** to inspect the original containers and streams. |
| Text | Read the original lines or use **Copy all** (Mod+C) or **Save TXT**. Long lines may wrap on screen. Copying and saving retain the original line breaks. |
| Sheets | Open a recognized body as a separate text document. Save the current draft first. The sheet list remains available while working with that archive. |

**Source → Storage** lists the input container and any decoded inner container separately. **Extract** saves the selected container as `.cfb` or the selected stream as `.bin` using its directory ID, even when two names match. These files may include private data. They contain the original bytes for inspection. They do not include edits. Extraction is limited to 16 MiB per item and refuses incomplete streams. Press Backspace to return to Source.

The source view and the draft have different jobs. The original preserves the input bytes for inspection. The importer matches visible text to source spans, and maps recognized font sizes, emphasis, colors, indentation, line spacing, ruby and running text. It can recover a supported footnote, explicit page breaks, a matched section schedule, and supported grids, pictures and drawings. The fallback typefaces and the editor's wrapping can shift line or page boundaries. An automatically wrapped line can be carried over as a break in a projected grid.

Table and drawing import requires matching model evidence. A missing rule hides an edge while keeping the two cell values separate. Verified PNG and JPEG frames can be placed automatically. Other recognized PNG and JPEG payloads can be inserted from **Objects**. A poster, diagram or formula can appear as part of the original artwork in the draft. Its graphic elements are read-only. To work with recognized equation characters as text, insert them from **Objects**. Page and print-date fields in the body retain their saved values. Original bookmarks, generated numbering and table-of-contents data are not regenerated. Unrecognized records remain in the original file.

**File → Export as** labels the source of each output. Original and edited HTML and Markdown can differ. These are flowing text formats. **Source line breaks · TXT** reads the original text in source order, as in `rjtd cat`. The regular TXT command follows the paragraphs of the current view. Use PDF for paginated output or PNG and SVG for just the current page. Diagnostic JSON describes the original and can include private text and metadata. Desktop users also have **Original PDF · rjtd** for the engine's own PDF output.

## Keyboard

Use **Mod** for Command on macOS or Ctrl on Windows and Linux. Use Option for Alt on macOS. Browsers and system shortcuts can take priority. You can reach the same commands from the menus or the compact menu button.

| Action | Keys |
| --- | --- |
| New document, new window | Alt+N or Mod+N, Mod+Shift+N |
| Open, recent files | Mod+O, Mod+Alt+O |
| Save JTD or ODT, save as | Mod+S, Mod+Shift+S |
| Export PDF, export as, print | Mod+E, Mod+Shift+E, Mod+P |
| Undo, redo | Mod+Z, Mod+Shift+Z or Mod+Y |
| Cut, copy, paste, select all | Mod+X, Mod+C, Mod+V, Mod+A |
| Find, replace | Mod+F, Mod+F2 or Mod+H |
| Next or previous match | Mod+L or Mod+G, Mod+Shift+G |
| Go to page or line | Alt+G |
| Bold, italic, underline | Mod+B, Mod+I, Mod+U |
| Character, paragraph, styles | Alt+L, Alt+T, F6 |
| Larger or smaller text | Mod+] or Alt+Shift+E, Mod+[ or Alt+Shift+R |
| Wider or tighter line spacing | Alt+Shift+Z, Alt+Shift+A |
| Left, right, center | Mod+Shift+L, Alt+Shift+H, Alt+Shift+C |
| Phonetic guide, symbols | Alt+R, Alt+F10 |
| Writing direction | Alt+V |
| Horizontal digit pair in vertical writing | Alt+Shift+T |
| Hyperlink, footnote | Mod+K, Mod+Alt+F |
| Page setup, Navigator | F7, F8 |
| Toggle formatting marks | Mod+Shift+8 |
| Page break | Mod+Enter |
| Previous page, next page | Page Up, Page Down |
| Select table cell | Mod+Alt+T |
| Next or previous cell | Tab, Shift+Tab |
| Line break inside a cell | Shift+Enter |
| Insert or delete a row or column | Alt+Enter, Alt+Delete |
| Zoom in, zoom out, 100% | Mod+=, Mod+Minus, Mod+0 |
| Settings | Mod+Comma |
| Toggle toolbar, show shortcuts | Mod+F1, F1 |
| Open the menu, move, choose, dismiss | F10, arrows or Tab, Enter or Space, Escape |

**Tables.** Choose **Insert → Table**, pick the dimensions, then move with Tab. Tab in the last cell adds a row. Use Shift+Enter to start another line in a cell. Use the alignment buttons for the current cell or for a selection of adjacent cells in the same row. The Table menu controls rows, columns, vertical merges and borders. Toggle the lower edge to show or hide a shared horizontal rule.

**Images.** Insert a PNG or JPEG as a block or inline. Select it for sizing and layout, including wrapping and foreground placement. Insert another picture in a separate paragraph.

**Clipboard.** A paste that would introduce unsupported formatting is rejected before modifying text or undo history. Formatted transfers between Nihime windows use a fragment built from the selection. It excludes the source container, header, footer and history. The macOS app and supporting browser clipboard events can carry the fragment along with text. The browser's menu Paste command reads plain text. Windows and Linux use the text clipboard. Paste complete tables or paragraphs into an empty line to keep their structure.

## Optional local checks

For the local original-page check, use a non-sensitive, redistributable JTD between 1 and 32 pages. The optional native batch tests require the project's controlled fixture set. Keep it outside the repository. Use a fresh temporary directory for generated examples.

```sh
export OPENJTD_SAMPLE=/path/to/sample.jtd
export OPENJTD_TEST_OUTPUT="$(mktemp -d)"
cargo test --locked -p nihime local_jtd_body_and_original_page -- --ignored
node --test tests/web.cjs

# With the full controlled fixture set available locally
export OPENJTD_FIXTURES=/path/to/controlled/native-fixtures
cargo test --locked -p nihime -- --include-ignored
node --test tests/web.cjs
```

Run `scripts/build-web.sh` before testing the generated reading program in the browser. The test edits a table, inserts a picture, downloads a JTD copy and verifies the picture, note, ruby and cells after reopening.

```sh
export OPENJTD_TEST_OUTPUT="$(mktemp -d)"
OPENJTD_SCREEN=reading cargo test --locked --bin nihime -- --ignored offscreen
OPENJTD_RICH="$OPENJTD_TEST_OUTPUT/Nihime-reading.jtd" node --test tests/web.cjs
```

Set `OPENJTD_SCREEN=verticaljtd` instead of `reading` to generate a separate vertical writing example with ruby and a two-digit date or time. The `OPENJTD_RICH` browser check expects the reading program.

Set `OPENJTD_TEST_FONT` to an individual TTF or OTF file and `OPENJTD_TEST_FAMILY` to its family name to check font selection and JTD reopening.

The synthetic case containing `WQ-1234-TA` also exercises JTD substitutions, save conflicts and reopening in the browser tests. Do not commit user fixtures. On macOS, the following checks exercise a private pasteboard and the two Quick Look render paths without registering file types.

```sh
cargo test --locked -p openjtd-host --lib isolated_pasteboard -- --ignored
./scripts/build-macos.sh
./scripts/check-quicklook.sh
```

For physical IME testing, select an input source, start Japanese conversion with *nihongo*, choose 日本語 and confirm. Undo once, then repeat and cancel with Escape. Try Hangul composition, selection replacement and a line break. Check the candidate window near the caret, especially after zooming or scrolling. Automated composition events cannot verify the OS candidate panel.
