# <img src="docs/app-icon.png" width="40" alt=""> Nihime · 二姫

**Nihime** (にひめ) is an open-source word processor for Ichitaro documents. Open, edit and save JTD files on your desktop or in a browser. Your documents stay on your device. No account or upload is required.

[Download Nihime](https://github.com/OpenJTD/nihime/releases/latest) · [Open Nihime in your browser](https://openjtd.github.io/nihime/) · [Get started](#get-started) · [Supported formats](#supported-formats) · [Editing guide](docs/editing.md) · [Build and test](docs/build.md)

![Nihime showing the opening senryu in vertical Japanese text](docs/editor.png)

## Get started

[Download a desktop package](https://github.com/OpenJTD/nihime/releases/latest) for macOS (Apple silicon), Windows (x64) or Linux (x86-64). Extract the archive before launching Nihime. The macOS build is ad hoc signed and has no Apple notarization. The Windows build is unsigned.

To build from source, run this command from the repository root with a current stable Rust toolchain.

```sh
cargo run --locked --release
```

For the browser version, follow the [local web setup](docs/build.md#browser). The [platform guide](docs/build.md#platform-builds) also covers macOS, Linux and Windows.

Try editing the opening poem, choose **File → New** for a blank page, or drop a JTD file onto the window. Switch between **Original**, **Edit** and **Preview** to compare the imported pages with your changes. Choose **File → Save** before closing. Nihime does not autosave.

## Writing in Japanese

- Switch between horizontal writing and vertical columns that read from right to left.
- Add ruby (振り仮名) on either side of the base text. Ruby inherits the color of the base text.
- Keep pairs of digits horizontal within a vertical line with *tate-chū-yoko* (縦中横).
- Use installed fonts on desktop or open a local TTF or OTF file in the browser.

![Ruby and horizontal digits in a vertical Japanese passage](docs/writing-ja.png)

Use the Navigator to jump between headings and pages. Format paragraphs, insert pictures and tables, and set up page numbers, margins and facing-page headers. See the [editing guide](docs/editing.md) for [keyboard shortcuts](docs/editing.md#keyboard) and [Japanese typesetting](docs/editing.md#japanese-typesetting).

## Supported formats

| Format | Open | Save | Export |
| --- | :---: | :---: | :---: |
| JTD | ✓ | ✓ | — |
| JTT / JTTC | ✓ | — | — |
| ODT | ✓ | ✓ | — |
| UTF-8 text | ✓ | — | ✓ |
| PDF, HTML, Markdown | — | — | ✓ |
| PNG, SVG | — | — | Current page |

**JTD is the default** for new documents, the sample poem and imported text. Opening an Ichitaro template creates a draft that saves to a new JTD. An opened ODT stays in ODT unless you choose **Save as JTD**.

### Compatibility

Nihime uses [rjtd](https://github.com/OpenJTD/rjtd) to read and write Ichitaro documents. Fonts, page breaks and object placement can differ from Ichitaro. Password-protected documents are unsupported.

Before writing a JTD, Nihime reopens the proposed file in memory and checks it against the draft. If they differ, the save stops. **Keep the original until you have checked the saved copy in Ichitaro.**

[What carries over from Ichitaro](docs/editing.md#what-carries-over-from-ichitaro) · [JTD saving](docs/editing.md#saving-a-formatted-jtd) · [Large documents](docs/editing.md#large-documents)

## Contributing

To report a compatibility issue, include your operating system, the Ichitaro version if known, and what changed when you opened or saved the file. A small sample you can share publicly helps us reproduce the problem. Please keep private documents and diagnostic exports out of public reports.

For code contributions, see [building and testing](docs/build.md) and the [JTD development notes](docs/development.md).

If Nihime helps you work with Ichitaro documents, a GitHub star helps others find it too.

## License

Nihime, its [app mark](assets/mark.svg) and its [sample poem](assets/senryu.txt) are licensed under the [GNU Affero General Public License, version 3 only](LICENSE) (`AGPL-3.0-only`).

[Bundled font notices](docs/fonts.md)
