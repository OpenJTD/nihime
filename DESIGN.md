---
name: Nihime
description: A trilingual document editor for desktop and web
colors:
  primary: "#1958bd"
  primary-hover: "#11489f"
  primary-active: "#0d3883"
  selection: "#c8dcfa"
  active: "#ddeaff"
  ink: "#21252c"
  secondary: "#505763"
  divider: "#ced1d6"
  desk: "#dedfe1"
  paper: "#ffffff"
  error: "#a2342e"
typography:
  title: {fontFamily: "BIZ UDPGothic", fontSize: "13px", fontWeight: 400}
  body: {fontFamily: "BIZ UDPGothic", fontSize: "13pt", fontWeight: 400, lineHeight: 1.7}
  narrow-body: {fontFamily: "BIZ UDPGothic", fontSize: "13pt", fontWeight: 400, lineHeight: 1.7}
  label: {fontFamily: "BIZ UDPGothic", fontSize: "12px", fontWeight: 400}
  status: {fontFamily: "BIZ UDPGothic", fontSize: "12px", fontWeight: 400}
rounded:
  field: "2px"
  button: "3px"
  dialog: "5px"
spacing:
  icon: "6px"
  narrow: "10px"
  gutter: "20px"
components:
  save:
    backgroundColor: "transparent"
    textColor: "{colors.primary}"
    rounded: "{rounded.button}"
    padding: "4px 6px"
  save-hover:
    backgroundColor: "#e7eaf0"
  save-active:
    backgroundColor: "{colors.active}"
  mode:
    backgroundColor: "{colors.active}"
    textColor: "#144fae"
    rounded: "{rounded.button}"
  sheet:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
  status:
    textColor: "{colors.secondary}"
    typography: "{typography.status}"
---

# Nihime

## Overview

**Local document editing in three languages**

Center the white sheet on a neutral gray workspace. Keep document commands and formatting in two compact rows above the sheet. Show the filename in the native window title or browser tab. The status bar holds page navigation, cursor position, character count, page arrangement and zoom.

- Keep the document and insertion point in view.
- Give common editing commands a consistent position and a localized tooltip.
- Share the printed page layout between preview and PDF.

## Colors

Use cobalt blue for the folded-page J mark, active tools, focus and selection. Keep inactive tools in charcoal on a pale gray toolbar. Small color details distinguish the folder, save, PDF and picture commands. Amber marks search matches. A dot in the window title indicates unsaved edits. In dark mode, use a graphite workspace and toolbars. Paper stays white. Preserve the colors stored in the document.

## Typography

Use BIZ UDPGothic for Japanese and English controls and Gothic A1 for Korean. Document text can also use BIZ UDPMincho or Gowun Batang. The default paragraph uses 13 pt text with 170% leading. Match a missing glyph to the corresponding Japanese or Korean family. Reserve space for readings above the base characters.

## Layout

Use two 34 px toolbar rows and a 28 px status bar. On macOS place the J beside the window controls and use the system menu bar. The web version uses the tab icon. The upper toolbar holds file commands, clipboard actions, insertion and view modes. The lower toolbar follows the selection. In preview and original view, hide the lower toolbar. On Windows, Linux and the web the menu button sits at the start of the first toolbar. Move the button to the status bar if the toolbars are hidden.

At automatic zoom, one page can grow to 120%. Below 620 px, reflow a single-column draft for reading and input when the content fits. Keep paper dimensions intact in preview and export. Place browser fields in the same scrolling coordinate system as their Iced dialog.

## Elevation & Depth

Use a fine border and a shallow shadow under the sheet. Show corner marks at the actual margins in full-page editing. Omit them on reflowed pages, in preview, in original view and in exported documents. Paint selection, the caret and composition feedback above the paper.

## Shapes

Keep page edges square and field and button corners slightly rounded. Reserve the folded corner for the application mark.

## Components

Menus and palettes preserve the selection. Show keyboard focus and the selected color independently. Keep language and theme choices together in Settings. Show native names for languages and distinguish the automatic option from a fixed choice. Dim unavailable commands. Keep the current filename and edited state visible when switching modes.

## Do's and Don'ts

- Keep the insertion point visible during composition.
- Preserve paper settings when reflowing a narrow view.
- Label the read-only source and the editable output clearly.
- Avoid implying that text extraction preserves source layout.
