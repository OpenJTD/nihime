# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

Rust and Iced on desktop and WebAssembly. rjtd renders the retained Ichitaro source. A shared editing model supplies page layout, checked JTD edits, ODT, PDF and print. A browser textarea and native IME events deliver text to the same history.

## Users

People revising Ichitaro documents, writers working in Japanese, Korean and English, and contributors checking conversion and composition.

## Product Purpose

Nihime (二姫, 니히메) is the OpenJTD editor powered by rjtd. Read original pages, edit an independent draft, and keep the result in a reusable document format. A user must be able to tell which version will appear in a PDF or on paper.

## Operating Context

Start from the editable sample, a blank page or a local file. Choose the interface language independently of the writing language. On smaller screens, keep text readable without altering the printed page.

## Capabilities and Constraints

The normal editor supports horizontal and vertical text, readings, digit pairs, one footnote, links, supported tables, pictures and a common page setup. The local rjtd writer saves a checked subset of JTD using observed records. The pinned engine limits JTD changes to supported equal-length text substitutions. The original view retains imported records for comparison. Unsupported changes stop before writing. [Deferred operations](docs/development.md) are documented here and developed on a separate branch. Users can also choose ODT or export PDF, HTML, Markdown, text, SVG and PNG.

## Evidence on Hand

The [sample](assets/letter.txt) and [editor capture](docs/editor.png) are safe to share. Local original documents stay outside the repository. The [editing guide](docs/editing.md) describes automated and manual checks.

## Product Principles

- Put the caret and the user's document first.
- Separate in-progress composition from the committed edit.
- Keep selections through formatting, language switching and zoom.
- Show the working format and distinguish original, draft and preview.
- Preserve the current document on import failure, save cancellation or file conflict.
