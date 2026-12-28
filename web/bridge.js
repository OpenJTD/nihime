import init, {
  key, composition, input, select_range, opened, open_failed, font_file, font_limit, file_limit, paste_result,
  submit, field_value, start_blank, save_result, copy_range, cut_selection, paste_rich
} from "./editor.js";

const byId = id => document.getElementById(id);
const editor = byId("body");
const picker = byId("file");
const fontPicker = byId("font-file");
const preedit = byId("preedit");
const fields = [...document.querySelectorAll(".field")];
const prefKey = "openjtd.preferences.v1";
const systemLanguage = () => navigator.language || "en";
let lang = systemLanguage().toLowerCase().split(/[-_.]/)[0];
let panel = "";
let composing = false;
let dirty = false;
let lastSent = "";
let lastSelection = "";
let ready = false;
let initFailed = false;
let queuedFile;
let readId = 0;
let focusField = "";
let destination;
let dialog = {offset:0, start:0, end:Infinity};
let imageOnly = false;
let imageInline = false;
let lastPosition = [0, 0, 18];
const t = (ko, en, ja) => lang === "ko" ? ko : lang === "ja" ? ja : en;
const localPrefs = () => {
  try { return localStorage.getItem(prefKey) ?? undefined; }
  catch { return undefined; }
};
try { lang = JSON.parse(localPrefs() || "{}").language || lang; } catch {}

function endpoints() {
  const { selectionStart:start, selectionEnd:end, selectionDirection } = editor;
  return selectionDirection === "backward" ? [end, start] : [start, end];
}
function selection() {
  if (editor.hidden || composing || editor.value !== lastSent) return;
  const range = endpoints();
  if (range.join() !== lastSelection) {
    lastSelection = range.join();
    select_range(...range);
  }
}
function commit() {
  if (composing || editor.hidden) return;
  if (editor.value === lastSent) return selection();
  lastSent = editor.value;
  const range = endpoints();
  lastSelection = range.join();
  input(lastSent, ...range);
}
function restoreFocus() {
  if (!editor.hidden && !composing && document.activeElement !== editor) {
    editor.focus({preventScroll:true});
  }
}
function release(node, url, delay = 30000) {
  setTimeout(() => { node.remove(); URL.revokeObjectURL(url); }, delay);
}
function download(name, blob) {
  const node = document.createElement("a");
  node.href = URL.createObjectURL(blob);
  node.download = name;
  node.hidden = true;
  document.body.appendChild(node);
  node.click();
  release(node, node.href);
}
async function unchanged(file, previous) {
  if (file.size !== previous.size) return false;
  const old = new Uint8Array(await previous.arrayBuffer());
  const current = new Uint8Array(await file.arrayBuffer());
  for (let i=0; i<old.length; i++) if (old[i] !== current[i]) return false;
  return true;
}
async function writeDocument(name, blob, choose, jtd) {
  try {
    if (jtd || ((choose || destination) && name.toLowerCase().endsWith(".odt"))) {
      const extension = jtd ? ".jtd" : ".odt";
      const labelType = jtd ? "一太郎 JTD" : "OpenDocument Text";
      if (destination && !destination.handle.name.toLowerCase().endsWith(extension)) choose = true;
      const label = t("다른 이름으로 저장", "Save as", "名前を付けて保存");
      if (typeof window.showSaveFilePicker === "function" && window.isSecureContext) {
        const handle = choose ? await window.showSaveFilePicker({
          suggestedName: name,
          types: [{ description: labelType, accept: { [blob.type]: [extension] } }],
          excludeAcceptAllOption:true,
        }) : destination.handle;
        if (!handle.name.toLowerCase().endsWith(extension)) throw new Error("extension");
        if (jtd && choose && (await handle.getFile()).size !== 0) {
          return save_result("conflict", "");
        }
        // Only continue a write to the handle explicitly chosen for this
        // document. A re-opened or downloaded file starts unbound.
        if (destination && (!choose || await handle.isSameEntry(destination.handle))) {
          try {
            if (!await unchanged(await handle.getFile(), destination.blob)) {
              return save_result("conflict", "");
            }
          } catch { return save_result("conflict", ""); }
        }
        const writer = await handle.createWritable();
        try { await writer.write(blob); await writer.close(); }
        catch (error) { await writer.abort().catch(()=>{}); throw error; }
        if (jtd && !await unchanged(await handle.getFile(), blob)) return save_result("conflict", "");
        destination = {handle, blob};
        return save_result("saved", handle.name);
      }
      if (jtd) {
        download(name, blob);
        return save_result("download", name);
      }
      const answer = window.prompt(label, name);
      if (answer === null) return save_result("cancel", "");
      name = answer.trim();
      if (!name || /[\\/\x00-\x1F]/.test(name)) throw new Error("name");
      if (!/\.odt$/i.test(name)) name += ".odt";
    }
    download(name, blob);
    save_result("saved", name);
  } catch (error) {
    save_result(error.name === "AbortError" ? "cancel" : "failed", "");
  }
}

function positionField(field) {
  const y = Number(field.dataset.top) - dialog.offset;
  field.style.top = y + "px";
  const above = Math.max(0, dialog.start - y);
  const below = Math.max(0, y + 34 - dialog.end);
  field.style.clipPath = "inset(" + above + "px 0 " + below + "px 0)";
  field.style.visibility = above + below >= 34 ? "hidden" : "";
}
const fragmentType = "application/x-openjtd-selection";
function writeSelection(event, text, pkg) {
  if (!event.clipboardData || !text) return false;
  event.clipboardData.setData("text/plain", text);
  if (pkg) event.clipboardData.setData(fragmentType, pkg);
  event.preventDefault();
  return true;
}
for (const type of ["copy", "cut"]) {
  editor.addEventListener(type, event => {
    if (editor.hidden || composing) return;
    selection();
    const {selectionStart:start,selectionEnd:end} = editor;
    if (start === end) return;
    const text = editor.value.slice(start, end);
    const pkg = copy_range(start, end, text);
    if (writeSelection(event, text, pkg) && type === "cut") cut_selection();
  });
}
editor.addEventListener("paste", event => {
  if (editor.hidden || composing || !event.clipboardData) return;
  const pkg = event.clipboardData.getData(fragmentType);
  if (!pkg) return;
  event.preventDefault();
  selection();
  const text = event.clipboardData.getData("text/plain");
  if (pkg.length > Math.ceil(file_limit() / 3) * 4 || text.length > file_limit()) return paste_result(undefined);
  paste_rich(text, pkg);
});

globalThis.openjtd = {
  reset_destination() {
    destination = undefined;
    readId++; // A new document or a sheet selection supersedes a pending read.
  },
  direct_save() { return Boolean(destination); },
  dialog_scroll(offset, top, height) {
    dialog = {offset, start:top, end:top+height};
    for (const field of fields) if (!field.hidden) positionField(field);
  },
  locale: systemLanguage,
  settings:localPrefs,
  prefs(json) { localStorage.setItem(prefKey, json); },
  pick_font() {
    fontPicker.value = "";
    fontPicker.click();
  },
  pick(image, inline) {
    imageInline = inline;
    imageOnly = image;
    picker.accept = image ? ".png,.jpg,.jpeg" : ".jtd,.jtt,.jttc,.odt,.txt";
    picker.value = "";
    picker.click();
  },
  new_window() {
    const target = new URL(location.href);
    target.hash = "blank";
    const win = window.open("about:blank", "_blank");
    if (!win) return false;
    win.opener = null;
    win.location.replace(target.href);
    return true;
  },
  copy_formatted(text, pkg) {
    const scratch = document.createElement("textarea");
    scratch.value = text;
    scratch.addEventListener("copy", event => writeSelection(event, text, pkg), {once:true});
    scratch.style.cssText = "position:fixed;left:-100vw;top:0";
    document.body.append(scratch);
    try { scratch.select(); return document.execCommand("copy"); }
    catch { return false; }
    finally { scratch.remove(); restoreFocus(); }
  },
  paste() {
    Promise.resolve().then(() => navigator.clipboard.readText()).then(paste_result, () => paste_result(undefined));
  },
  print_pages(html) {
    const frame = document.createElement("iframe");
    frame.className = "print";
    frame.setAttribute("aria-hidden", "true");
    frame.srcdoc = html;
    frame.onload = () => {
      const finish = () => { frame.remove(); restoreFocus(); };
      frame.contentWindow.addEventListener("afterprint", finish, {once:true});
      setTimeout(finish, 120000);
      frame.contentWindow.focus();
      frame.contentWindow.print();
    };
    document.body.append(frame);
  },
  save_copy(name, bytes, mime, choose, jtd) {
    // The Rust slice is valid only for this call. A Blob copies it immediately.
    const blob = new Blob([bytes], {type:mime});
    queueMicrotask(() => writeDocument(name, blob, choose, jtd));
  },
  status(title, language, editing, changed, form, mode) {
    if (document.title !== title) document.title = title;
    lang = language;
    const links = byId("project").querySelectorAll("a");
    links[0].textContent = t("소스 코드", "Source", "ソースコード");
    links[2].textContent = t("고지", "Notices", "ライセンス情報");
    document.documentElement.lang = lang;
    editor.lang = lang;
    editor.setAttribute("aria-label", t("본문", "Document", "本文"));
    dirty = changed;
    if (form !== panel) {
      dialog = {offset:0, start:0, end:Infinity};
      focusField = form === "replace" ? "find" : form;
      for (const field of fields) field.hidden = true;
      panel = form;
    }
    editor.hidden = !editing;
    document.body.dataset.mode = mode;
    document.body.dataset.panel = panel;
    if (editing && !composing) restoreFocus();
    if (!editing) preedit.hidden = true;
    if (!ready) {
      ready = true;
      const request = queuedFile;
      queuedFile = undefined;
      if (request) queueMicrotask(() => readFile(request));
      else if (location.hash === "#blank") queueMicrotask(start_blank);
    }
  },
  set_text(text, anchor, focus) {
    if (composing) return;
    lastSent = text;
    lastSelection = [anchor, focus].join();
    if (editor.value !== text) editor.value = text;
    if (endpoints().join() !== lastSelection) {
      editor.setSelectionRange(Math.min(anchor, focus), Math.max(anchor, focus),
                               anchor > focus ? "backward" : "forward");
    }
    restoreFocus();
  },
  position(x, y, height) {
    x = Math.min(innerWidth - 8, Math.max(2, x));
    y = Math.min(innerHeight - 20, Math.max(1, y));
    lastPosition = [x, y, height];
    Object.assign(editor.style, { left:x+"px", top:y+"px", height:height+"px", fontSize:Math.max(16, height)+"px" });
  },
  place_field(id, label, value, x, y, w, dark) {
    const field = byId(id);
    const running = (panel === "setup" || panel === "setup-facing") &&
      (id === "header" || id === "footer" || (panel === "setup-facing" && (id === "even-header" || id === "even-footer")));
    if (!running && panel !== id && !(panel === "replace" && id === "find")) return;
    field.lang = lang;
    field.placeholder = label;
    field.classList.toggle("dark", dark);
    field.setAttribute("aria-label", label);
    if (field.hidden || document.activeElement !== field) field.value = value;
    field.hidden = false;
    field.dataset.top = String(y);
    Object.assign(field.style, {left:x+"px", width:w+"px"});
    positionField(field);
    if (focusField === id) {
      focusField = "";
      field.focus({preventScroll:true});
      field.select();
    }
  }
};

editor.addEventListener("compositionstart", () => {
  composing = true;
  composition(true);
});
editor.addEventListener("compositionupdate", event => {
  const [x, y, height] = lastPosition;
  preedit.textContent = event.data;
  preedit.hidden = !event.data;
  Object.assign(preedit.style, {left:x+"px", top:y+"px", fontSize:Math.max(14, height)+"px"});
  if (x + preedit.offsetWidth > innerWidth) preedit.style.left = Math.max(0, innerWidth-preedit.offsetWidth-6)+"px";
});
editor.addEventListener("compositionend", () => {
  preedit.hidden = true;
  preedit.textContent = "";
  composing = false;
  composition(false);
  queueMicrotask(commit);
});
editor.addEventListener("beforeinput", event => {
  if (composing || event.isComposing) return;
  if (event.inputType === "historyUndo" || event.inputType === "historyRedo") {
    event.preventDefault();
    key("KeyZ", true, event.inputType === "historyRedo", false, false);
    return;
  }
  selection();
});
editor.addEventListener("input", event => { if (!event.isComposing) commit(); });
editor.addEventListener("selectionchange", selection);
document.addEventListener("selectionchange", selection);
for (const field of fields) {
  field.addEventListener("input", () => field_value(field.id, field.value));
}

window.addEventListener("keydown", event => {
  if (event.key === "Escape") {
    queuedFile = undefined;
    readId++;
  }
  if (!ready) return;
  const primary = event.ctrlKey || event.metaKey;
  const code = event.code || event.key;
  if (event.isComposing || composing || event.keyCode === 229) {
    event.stopImmediatePropagation();
    return;
  }
  if (fields.includes(event.target)) {
    event.stopImmediatePropagation();
    if (code === "Enter" || code === "NumpadEnter") {
      event.preventDefault();
      submit(event.target.id, event.shiftKey);
    } else if (code === "Escape") {
      event.preventDefault();
      key("Escape", false, false, false, false);
    }
    return;
  }
  if (event.target === editor) {
    event.stopImmediatePropagation();
    if (primary && ["KeyX","KeyC","KeyV"].includes(code)) return;
  }
  if (key(code, primary, event.shiftKey, event.altKey, panel === "menu" || panel === "settings")) {
    event.preventDefault();
    event.stopImmediatePropagation();
  }
}, true);
window.addEventListener("beforeunload", event => {
  if (dirty || composing) {
    event.preventDefault();
    event.returnValue = true;
  }
});

// Keep at most the newest File while the editor starts. Read bytes only
// after the Rust message channel and its size limit are available.
function load(file, image, inline=false) {
  if (!file) return;
  const request = {file, image, inline, id:++readId};
  if (ready) return readFile(request);
  queuedFile = request;
  if (initFailed) initialize();
}
async function readFile({file, image, inline, id}) {
  if (id !== readId) return;
  if (file.size > file_limit()) return open_failed(true);
  try {
    const data = new Uint8Array(await file.arrayBuffer());
    if (id === readId) opened(file.name, data, image, inline);
  } catch {
    if (id === readId) open_failed(false);
  }
}
fontPicker.addEventListener("change", async () => {
  const file = fontPicker.files[0];
  if (!file) return;
  fontPicker.value = "";
  if (file.size > font_limit()) return font_file(new Uint8Array(), true);
  let data;
  try {
    data = new Uint8Array(await file.arrayBuffer());
  } catch {
    data = new Uint8Array();
  }
  font_file(data, false);
});
picker.addEventListener("change", () => load(picker.files[0], imageOnly, imageInline));
window.addEventListener("dragover", event => {
  if (event.dataTransfer.types.includes("Files")) event.preventDefault();
});
window.addEventListener("drop", event => {
  const file = event.dataTransfer.files[0];
  if (file) {
    event.preventDefault();
    load(file, /\.(png|jpe?g)$/i.test(file.name));
  }
});
async function initialize() {
  initFailed = false;
  const notice = byId("iced");
  if (notice) notice.textContent = t("니히메 여는 중…", "Opening Nihime…", "二姫を起動しています…");
  try {
    await init();
  } catch {
    initFailed = true;
    if (!notice) return;
    const retry = document.createElement("button");
    retry.type = "button";
    retry.textContent = t("다시 시도", "Retry", "再試行");
    retry.addEventListener("click", initialize, {once:true});
    const message = document.createElement("div");
    message.textContent = t("편집기를 불러오지 못했습니다. ", "Could not load the editor. ", "エディターを読み込めませんでした。");
    message.append(retry);
    notice.replaceChildren(message);
  }
}
await initialize();
