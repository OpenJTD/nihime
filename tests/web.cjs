// Optional integration test. Run with Node, Playwright and Chromium after building dist/web.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { test } = require("node:test");
const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");

const webDir = process.env.OPENJTD_WEB_DIR || path.join(__dirname, "../dist/web");
const mime = {
  "index.html": "text/html;charset=utf-8",
  "editor.js": "text/javascript",
  "bridge.js": "text/javascript",
  "editor_bg.wasm": "application/wasm",
  "mark.svg": "image/svg+xml",
};

test("Nihime · IME, languages, tables, images, pages, PDF and editable copies", { timeout: 160000 }, async (t) => {
  const server = http.createServer((req, res) => {
    if (!req.url.startsWith("/nihime/")) return res.writeHead(404).end();
    const file = req.url.slice("/nihime/".length) || "index.html";
    if (!Object.hasOwn(mime, file)) return res.writeHead(404).end();
    res.setHeader("Content-Type", mime[file]);
    fs.createReadStream(path.join(webDir, file)).pipe(res);
  });
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  t.after(() => server.close());
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1220, height: 820 }, locale: "ko-KR" });
  page.setDefaultTimeout(12000);
  // Observe the browser's print handoff. No system print UI or job is run.
  await page.addInitScript(() => {
    window.print = () => {
      parent.document.body.dataset.printed = JSON.stringify(Array.from(document.images,
        img => [img.complete, img.naturalWidth, img.naturalHeight]));
      dispatchEvent(new Event("afterprint"));
    };
  });
  const failures = [];
  page.on("pageerror", e => failures.push(e.message));
  page.on("console", m => { if (m.type() === "error") failures.push(m.text().slice(0, 240)); });
  const field = page.locator("#body");
  t.after(async () => {
    if (failures.length) t.diagnostic(JSON.stringify(failures));
  });
  const frames = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(resolve)))));
  const expectText = s => page.waitForFunction(v => document.querySelector("#body").value === v, s);
  const mode = v => page.waitForFunction(v => document.body.dataset.mode === v, v);
  const panel = v => page.waitForFunction(v => document.body.dataset.panel === v, v);
  const language = async lang => {
    await page.waitForFunction(v => document.documentElement.lang === v, lang);
    const name = {ko:"니히메", en:"Nihime", ja:"二姫"}[lang];
    assert.ok((await page.title()).endsWith(" — " + name));
  };
  const dirty = b => page.waitForFunction(v => document.title.startsWith("●") === v, b);
  const key = async k => { await page.keyboard.press(k); await frames(); };
  const ime = await page.context().newCDPSession(page);
  const compose = text => ime.send("Input.imeSetComposition", {text,selectionStart:text.length,selectionEnd:text.length});
  const insert = async text => { await ime.send("Input.insertText", {text}); await frames(); };
  async function click(x, y) {
    await page.mouse.move(x, y);
    await frames();
    await page.mouse.click(x, y, {delay:36});
    await frames();
  }
  async function download(action, ext) {
    const [file] = await Promise.all([page.waitForEvent("download"),action()]);
    assert.ok(file.suggestedFilename().endsWith(ext), file.suggestedFilename());
    return {name:file.suggestedFilename(), mimeType:"application/octet-stream", buffer:fs.readFileSync(await file.path())};
  }
  async function fileCommand(index) {
    await click(22,16);
    await panel("menu");
    await key("Home");
    await key("Enter");
    await key("Home");
    for (let i=0; i<index; i++) await key("ArrowDown");
    await key("Enter");
  }
  async function odtCopy() {
    await page.evaluate(() => { window.showSaveFilePicker = undefined; });
    page.once("dialog", dialog => dialog.accept(dialog.defaultValue()));
    return download(() => fileCommand(6),".odt");
  }
  async function newJtdCopy(modified = true) {
    await page.evaluate(() => { window.showSaveFilePicker = undefined; });
    await key("Control+s");
    await panel("menu");
    const result=await download(()=>key("Enter"),".jtd");
    await panel("");
    assert.equal(result.buffer.subarray(0,8).toString("hex"),"d0cf11e0a1b11ae1");
    assert.ok(!result.buffer.includes(Buffer.from("OpenJTD.Edit","utf16le")));
    await dirty(modified);
    return result;
  }
  async function open(file) {
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), key("Control+o")]);
    await chooser.setFiles(file);
    await frames();
  }
  async function find(text) {
    await key("Control+f");
    await panel("find");
    await page.locator("#find").fill(text);
    await key("Enter");
    await page.waitForFunction(s => {
      const f = document.getElementById("body");
      return f.value.slice(f.selectionStart, f.selectionEnd) === s;
    },text);
    await key("Escape");
  }
  async function dropImage() {
    await page.evaluate(async () => {
      const tile = document.createElement("canvas");
      tile.width = 80;
      tile.height = 40;
      const g = tile.getContext("2d");
      g.fillStyle = "#148676";
      g.fillRect(0, 0, 80, 40);
      const file = new File([await new Promise(r => tile.toBlob(r))], "sample.png", {type:"image/png"});
      const transfer = new DataTransfer();
      transfer.items.add(file);
      window.dispatchEvent(new DragEvent("drop", {dataTransfer:transfer}));
    });
    await page.waitForFunction(() => document.getElementById("body").value.includes("\ufffc"));
  }
  await page.goto("http://127.0.0.1:" + server.address().port + "/nihime/");
  await field.waitFor({state:"visible"});
  await frames();
  const sample = fs.readFileSync(path.join(__dirname, "../assets/senryu.txt"), "utf8").trimEnd();
  await expectText(sample);
  await language("ko");
  await key("F1");
  await panel("help");
  await page.locator("#project").waitFor({state:"visible"});
  await key("Escape");
  await panel("");
  await page.locator("#project").waitFor({state:"hidden"});
  // As at initial startup, let Iced install its input subscription and
  // finish the first paint before sending the next file-picker shortcut.
  async function reloadSample() {
    await page.reload();
    await field.waitFor({state:"visible"});
    await mode("edit");
    await panel("");
    await expectText(sample);
    await frames();
  }
  assert.ok((await page.title()).startsWith("一姫二太郎.jtd"));
  const firstJtd = await newJtdCopy(false);
  assert.equal(firstJtd.name, "一姫二太郎.jtd");
  await open(firstJtd);
  await expectText(sample);
  await mode("edit");
  await reloadSample();
  t.diagnostic("The opening senryu saves to JTD by default");
  if (process.env.OPENJTD_TEST_FONT) {
    const family = process.env.OPENJTD_TEST_FAMILY;
    assert.ok(family, "Set OPENJTD_TEST_FAMILY to the TTF or OTF family name");
    await key("Alt+n");
    await expectText("");
    await insert("Nihime");
    await key("Control+a");
    async function pickFont(file) {
      await click(206, 50);
      await panel("menu");
      await key("End");
      const [chooser] = await Promise.all([page.waitForEvent("filechooser"), key("Enter")]);
      assert.equal(await chooser.element().getAttribute("id"), "font-file");
      await chooser.setFiles(file);
      await panel("");
      await frames();
      await expectText("Nihime");
    }
    await pickFont({name:"broken.ttf", mimeType:"font/ttf", buffer:Buffer.from("invalid")});
    await pickFont(process.env.OPENJTD_TEST_FONT);
    const saved = await odtCopy();
    assert.equal(saved.buffer.subarray(0,2).toString(), "PK");
    await dirty(false);
    await page.evaluate(() => { window.showSaveFilePicker = undefined; });
    await fileCommand(6);
    const file = await download(() => key("Enter"), ".jtd");
    assert.ok(file.buffer.includes(Buffer.from(family, "utf16le").swap16()), "missing JTD family name");
    assert.ok(file.buffer.length < 16384, "unexpected font data in JTD");
    await key("Escape");
    await open(file);
    await expectText("Nihime");
    await mode("edit");
    assert.deepEqual(failures, []);
    t.diagnostic("Invalid font, local face selection, ODT, JTD font reference and reopening");
    if (process.env.OPENJTD_FONTS_ONLY) return;
    await reloadSample();
  }
  if (process.env.OPENJTD_RICH) {
    // The reusable reading example is generated by the offscreen test.
    await open(process.env.OPENJTD_RICH);
    await page.waitForFunction(() => document.getElementById("body").value.includes("開場・本の交換"));
    await mode("edit");
    const before = await field.inputValue();
    await find("開場・本の交換");
    await insert("本と詩集の交換会");
    const changed = before.replace("開場・本の交換", "本と詩集の交換会");
    await expectText(changed);
    await key("Control+End");
    await key("Enter");
    await dropImage();
    const withImage = await field.inputValue();
    assert.ok(withImage.startsWith(changed));
    await page.evaluate(() => { window.showSaveFilePicker = undefined; });
    await key("Control+Shift+s");
    await panel("menu");
    const copy = await download(() => key("Enter"), ".jtd");
    await panel("");
    await dirty(true);
    assert.ok(copy.buffer.includes(Buffer.from("89504e470d0a1a0a", "hex")));
    await reloadSample();
    await open(copy);
    await expectText(withImage);
    await mode("edit");
    await dirty(false);
    const html = (await exportItem(2, ".html")).toString();
    for (const value of ["ろうどくかい", "本と詩集の交換会", "当日受付", "4月12日", "data:image/png"]) {
      assert.ok(html.includes(value), value);
    }
    t.diagnostic("JTD table, text replacement, picture insertion, ruby, note and reopening");
    assert.deepEqual(failures, []);
    await reloadSample();
  }
  // Check actual controls, including the narrow row of paragraph commands.
  await click(645, 50); // Center
  await dirty(true);
  await click(235, 16); // Undo
  await dirty(false);
  await click(540, 50); // Text color palette
  await panel("menu");
  await key("Escape");
  await panel("");
  await expectText(sample);
  const chooseLanguage = async index => {
    await panel("settings");
    await key("Home");
    for (let i = 0; i < index; i++) await key("ArrowDown");
    await key("Enter");
    await key("Escape");
    await panel("");
  };
  await click(22, 16); // The command row now starts with Menu.
  await panel("menu");
  await key("End");
  await key("ArrowUp");
  await key("Enter"); // Settings
  await chooseLanguage(2);
  await language("en");
  await page.reload();
  await field.waitFor({state:"visible"});
  await frames();
  await language("en");

  await key("Control+,");
  await chooseLanguage(0); // Follow the browser again.
  await language("ko");
  await key("Control+F1");
  await click(22, 806); // Menu stays reachable in the footer with both toolbars hidden.
  await panel("menu");
  await key("Escape");
  await key("Control+F1");
  assert.equal(await page.evaluate(() => JSON.parse(localStorage.getItem("openjtd.preferences.v1")).language), undefined);
  await key("Control+,");
  await chooseLanguage(3);
  await language("ja");
  await expectText(sample);
  assert.equal(await field.getAttribute("aria-label"), "本文");
  t.diagnostic("Settings, system language, three overrides and toolbar visibility");
  const fallback = await browser.newPage({ locale:"fr-FR", viewport:{width:390,height:700} });
  try {
    await fallback.goto(page.url());
    await fallback.locator("#body").waitFor({state:"visible",timeout:12000});
    assert.equal(await fallback.locator("html").getAttribute("lang"), "en");
    assert.equal(await fallback.locator("#body").getAttribute("aria-label"), "Document");
  } finally {
    await fallback.close();
  }
  t.diagnostic("An unsupported system locale starts in English");

  await key("Control+a");
  await compose("に");
  await compose("にほん");
  await dirty(false);
  assert.equal(await field.inputValue(), "にほん");
  await insert("日本語");
  await dirty(true);
  await key("Control+z");
  await expectText(sample);
  await dirty(false);
  await key("Control+Shift+z");
  await expectText("日本語");
  // The opening poem is vertical. Match the blank paste destination's page setup.
  await key("Alt+v");
  await panel("menu");
  await key("Home");
  await key("Enter");
  await panel("");
  await key("Enter");
  await compose("ㅎ");
  await compose("한");
  await insert("한국어");
  await insert(" Hello 𠮷");
  await expectText("日本語\n한국어 Hello 𠮷");
  await find("日本語");
  await key("Alt+r");
  await panel("reading");
  await page.locator("#reading").fill("にほんご");
  await key("Enter");
  await panel("");
  await expectText("日本語\n한국어 Hello 𠮷");
  await find("한국어");
  await key("Control+u");
  await key("Control+f");
  await panel("find");
  await page.locator("#find").fill("Hello");
  await key("Enter");
  await key("Escape");
  await insert("English");
  await expectText("日本語\n한국어 English 𠮷");
  await key("Control+End");
  await key("Control+Enter");
  await insert("Page 2");
  await key("F7");
  await panel("setup");
  await page.locator("#header").fill("서울 & 東京");
  await page.locator("#footer").fill("Nihime 편집");
  await key("Enter");
  await panel("");
  await dirty(true);
  const pdf = await download(() => key("Control+e"), ".pdf");
  assert.equal(pdf.buffer.subarray(0,5).toString(), "%PDF-");
  assert.equal((pdf.buffer.toString("latin1").match(/\/Type\s*\/Page\b/g) || []).length,2);
  await dirty(true);
  await key("Control+p");
  await page.waitForFunction(() => !!document.body.dataset.printed);
  const printed = await page.evaluate(() => JSON.parse(document.body.dataset.printed));
  assert.equal(printed.length, 2);
  assert.ok(printed.every(([done, width, height]) => done && width>600 && height>1000));
  t.diagnostic("Two decoded pages handed to the print API without a PDF plug-in");
  await key("Alt+n");
  await panel("menu");
  await key("Escape");
  await dirty(true);
  await expectText("日本語\n한국어 English 𠮷\nPage 2");
  t.diagnostic("Japanese and Korean IME, supplementary characters, search, PDF and cancel");

  await click(478, 16); // Insert table
  await panel("menu");
  await key("Enter");
  await panel("");
  await insert("항목");
  await key("Tab");
  await insert("住所");
  await key("Tab");
  await insert("123");
  assert.match(await field.inputValue(), /항목\t住所\t123/);
  await key("Control+End");
  await dropImage();
  const before = await field.inputValue();
  const saved = await odtCopy();
  assert.equal(saved.buffer.subarray(0,2).toString(), "PK");
  assert.ok(saved.buffer.includes(Buffer.from("Pictures/")));
  await dirty(false);
  await key("Alt+n");
  await expectText("");
  await open(saved);
  await expectText(before);
  await key("F7");
  await panel("setup");
  await page.locator("#header").waitFor({state:"visible"});
  assert.equal(await page.locator("#header").inputValue(),"서울 & 東京");
  assert.equal(await page.locator("#footer").inputValue(),"Nihime 편집");
  await key("Escape");
  await panel("");
  const reopened = await download(() => key("Control+s"), ".odt");
  assert.ok(reopened.buffer.equals(saved.buffer), "ODT changed after reopening");
  await find("日本語");
  await key("Alt+r");
  await panel("reading");
  await page.locator("#reading").waitFor({state:"visible"});
  assert.equal(await page.locator("#reading").inputValue(),"にほんご");
  await key("Escape");
  // Exercise the actual ClipboardEvent handlers without touching the system clipboard.
  await key("Control+a");
  const selection = await field.evaluate(element => {
    const clipboardData = new DataTransfer();
    element.dispatchEvent(new ClipboardEvent("copy", {clipboardData, cancelable:true}));
    return Array.from(clipboardData.types, type => [type, clipboardData.getData(type)]);
  });
  assert.equal(selection.find(([type])=>type==="text/plain")?.[1], before);
  assert.ok(selection.some(([type,value]) => type==="application/x-openjtd-selection" && value.startsWith("UEs")));
  await key("Alt+n");
  await expectText("");
  await field.evaluate((element,selection) => {
    const clipboardData = new DataTransfer();
    for (const [type,value] of selection) clipboardData.setData(type, value);
    element.dispatchEvent(new ClipboardEvent("paste", {clipboardData, cancelable:true}));
  },selection);
  await expectText(before);
  await key("Control+z");
  await expectText("");
  await key("Control+y");
  await expectText(before);
  await key("F7");
  await panel("setup");
  await page.locator("#header").waitFor({state:"visible"});
  assert.equal(await page.locator("#header").inputValue(),"");
  assert.equal(await page.locator("#footer").inputValue(),"");
  await page.locator("#header").fill("서울 & 東京");
  await page.locator("#footer").fill("Nihime 편집");
  await key("Enter");
  await panel("");
  const pasted = await odtCopy();
  assert.ok(pasted.buffer.equals(saved.buffer), "Rich paste changed the formatted body");
  t.diagnostic("Repeated headers and footers, rich paste, table and picture restored together");
  await open({name:"invalid.jtd",mimeType:"application/octet-stream",buffer:Buffer.from("bad")});
  await expectText(before);
  await dirty(false);
  t.diagnostic("Saved real table and image in a stable ODT and retained draft on failed import");
  if (process.env.OPENJTD_SAMPLE) {
    const source = process.env.OPENJTD_SAMPLE;
    const original = fs.readFileSync(source);
    await open(source);
    await mode("original");
    const text = await field.inputValue();
    assert.ok(text.length > 0);
    await key("PageDown");
    const pdf = await download(() => key("Control+e"), ".pdf");
    assert.equal(pdf.buffer.subarray(0,5).toString(), "%PDF-");
    await key("Escape");
    await mode("edit");
    if (text.includes("WQ-1234-TA")) {
      await find("WQ-1234-TA");
      await insert("KR-6789-JP");
      await expectText(text.replace("WQ-1234-TA","KR-6789-JP"));
      await click(22, 16); // Menu
      await panel("menu");
      await key("Home");
      await key("Enter"); // File
      await key("End");
      await key("ArrowUp");
      await key("ArrowUp"); // Export JTD copy, before Print and Document info
      await key("Enter");
      const copy = await download(() => key("Enter"), ".jtd");
      assert.equal(copy.buffer.length, original.length);
      assert.ok(!copy.buffer.equals(original));
      await dirty(true);
      await key("Control+z");
      await dirty(false);
      await open(copy);
      await mode("original");
      await expectText(text.replace("WQ-1234-TA","KR-6789-JP"));
      await key("Escape");
      await mode("edit");
      await find("KR-6789-JP");
      await insert("東京-1234-JP");
      await page.evaluate(() => {
        window.oldPicker = window.showSaveFilePicker;
        window.showSaveFilePicker = undefined;
      });
      await key("Control+Shift+s");
      await panel("menu");
      const fallback = await download(()=>key("Enter"), ".jtd");
      await panel("");
      await dirty(true);
      await page.evaluate(() => {
        const state = window.jtd = {file:new Blob(), chosen:0, committed:0};
        const handle = {
          name:"test.jtd",
          getFile: async () => state.file,
          isSameEntry: async h => h === handle,
          createWritable: async () => ({
            write: async blob => { state.next = blob; },
            close: async () => { state.file = state.next; state.committed++; }
          })
        };
        window.showSaveFilePicker = async () => { state.chosen++; return handle; };
      });
      const saveJtd = async (first=false) => {
        await key("Control+s");
        if (first) {await panel("menu");await key("Enter");} else {await panel("");}
        await frames();
      };
      const written = async () => Buffer.from(await page.evaluate(async () =>
        Array.from(new Uint8Array(await jtd.file.arrayBuffer()))));
      await saveJtd(true);
      await dirty(false);
      assert.ok((await written()).equals(fallback.buffer));
      await find("東京-1234-JP");
      await insert("서울-1234-JP");
      await saveJtd();
      await dirty(false);
      const savedJtd = await written();
      assert.ok(!savedJtd.equals(fallback.buffer));
      await find("서울-1234-JP");
      await insert("大阪-1234-JP");
      await page.evaluate(() => { jtd.file = new Blob(["changed"]); });
      await saveJtd();
      await dirty(true);
      assert.deepEqual(await page.evaluate(()=>[jtd.chosen,jtd.committed]),[1,2]);
      assert.equal((await written()).toString(), "changed");
      await key("Escape");
      await key("Control+z");
      await dirty(false);
      await page.evaluate(() => { window.showSaveFilePicker = window.oldPicker; });
      await open({...copy,name:"test.jtd",buffer:savedJtd});
      await mode("original");
      await expectText(text.replace("WQ-1234-TA","서울-1234-JP"));
      await key("Escape");
      t.diagnostic("JTD download, Save As, direct save, conflict and reopen");
    }
    assert.ok(fs.readFileSync(source).equals(original));
    t.diagnostic("Original pages and PDF, source retained");
  }
  async function exportItem(index,extension) {
    await key("Control+Shift+e");
    await panel("menu");
    await key("Home");
    for(let i=0;i<index;i++) await key("ArrowDown");
    const data=await download(()=>key("Enter"),extension);
    await panel("");
    return data.buffer;
  }
  await key("Alt+n");
  await expectText("");
  await insert("春の京都\n桜の下で、12時に会いましょう。\n集合場所は駅の北口です。 詳細");
  await key("Alt+v");
  await panel("menu");
  await key("Home");
  await key("ArrowDown");
  await key("Enter");
  await panel("");
  await find("京都");
  await key("Alt+r");
  await panel("reading");
  await page.locator("#reading").fill("きょうと");
  await key("Enter");
  await find("12");
  await key("Alt+Shift+t");
  await find("北口");
  await key("Alt+Shift+p");
  await find("詳細");
  await key("Control+k");
  await panel("link");
  await page.locator("#link").fill("https://example.com/?a=1&b=two");
  await key("Enter");
  await panel("");
  await key("Control+End");
  await key("Control+Alt+f");
  await panel("note");
  await page.locator("#note").fill("雨天の場合は改札で集合。");
  await key("Enter");
  await panel("");
  await key("F8");
  await panel("menu");
  await key("Home");
  await key("Enter");
  await panel("");
  await dirty(true);
  const sampleText = await field.inputValue();
  assert.ok(sampleText.includes("*1"),sampleText);
  const html=(await exportItem(2,".html")).toString();
  for (const tag of ["vertical-rl","<rt>きょうと</rt>","text-combine-upright:all","雨天の場合","https://example.com/?a=1&amp;b=two"]) {
    assert.ok(html.includes(tag),tag);
  }
  const md=(await exportItem(3,".md")).toString();
  assert.match(md,/きょうと/);
  const firstSvg=await exportItem(5,".svg");
  assert.match(firstSvg.toString().slice(0,160),/<svg/);
  await key("Control+Shift+8");
  const afterMarks=await exportItem(5,".svg");
  assert.ok(afterMarks.equals(firstSvg),"screen marks do not change exported pages");
  await key("Control+Shift+8");
  const png=await exportItem(4,".png");
  assert.equal(png.subarray(1,4).toString(),"PNG");
  if(process.env.OPENJTD_TEST_OUTPUT){
    await page.screenshot({path:path.join(process.env.OPENJTD_TEST_OUTPUT,"web-writing.png")});
  }
  assert.ok(!html.includes("text-emphasis:dot"),"development emphasis shortcut leaked");
  const vertical=await newJtdCopy();
  const jp=await odtCopy();
  if (process.env.OPENJTD_TEST_OUTPUT) {
    fs.writeFileSync(path.join(process.env.OPENJTD_TEST_OUTPUT,"web-writing.odt"), jp.buffer);
  }
  await dirty(false);
  await open(jp);
  await mode("edit");
  await expectText(sampleText);
  await dirty(false);
  const reopenedHtml=(await exportItem(2,".html")).toString();
  assert.ok(reopenedHtml===html,"ODT reopening keeps the vertical document and annotations");
  {
    await open(vertical);
    await mode("edit");
    await expectText(sampleText);
    const html2=(await exportItem(2,".html")).toString();
    assert.equal(html2,html,"JTD reopening keeps the vertical document and annotations");
  }
  t.diagnostic("Vertical composition, phonetic guides, horizontal digits, footnotes, links, navigator, Markdown, HTML, SVG, PNG and reopening");

  if (process.env.OPENJTD_FIXTURES) {
    const fixtures=process.env.OPENJTD_FIXTURES;
    for (const [file,token] of [
      ["writing-vertical.jtd", ""],
      ["writing-tatechuyoko.jtd", "12"],
      ["ruby-footnote.jtd", "日本語"],
      ["table-empty-cells.jtd", "R01C02"],
      ["table-cross-page.jtd", "R03C02"],
      ["pages-mixed-section.jtd", ""],
      ["shapes-order.jtd", ""],
      ["image-inline.jtd", "\ufffc"],
      ["equation-native.jtd", "x2+y2=z2"],
      ["fields-bookmark-link.jtd", "example.com"],
      ["template-jtt.jtt", ""],
      ["template-jttc.jttc", ""]
    ]) {
      await open(path.join(fixtures,file));
      await mode("original");
      await key("F8");
      await panel("menu");
      await key("ArrowRight");
      await key("ArrowRight");
      if (file === "template-jttc.jttc") {
        await key("Home");
        await key("Enter"); // Storage
        await key("Home");
        const cfb = await download(() => key("Enter"), ".container-1.cfb");
        assert.ok(cfb.buffer.equals(fs.readFileSync(path.join(fixtures, file))));
        await panel("");
        await dirty(false);
      } else if (file === "writing-tatechuyoko.jtd") {
        await key("ArrowRight"); // Original text
        // Capture only this browser's synthetic copy event, never the system clipboard.
        await page.evaluate(() => {
          const execute = document.execCommand;
          document.execCommand = command => {
            document.execCommand = execute;
            if (command !== "copy") return false;
            const clipboardData = new DataTransfer();
            document.activeElement.dispatchEvent(new ClipboardEvent("copy", {clipboardData, cancelable:true}));
            window.copiedOriginal = clipboardData.getData("text/plain");
            return true;
          };
        });
        await key("Control+c");
        await key("Escape");
        await panel("");
        const source = (await exportItem(7, ".source.txt")).toString();
        assert.ok(source.includes("12、34"));
        assert.ok(await page.evaluate(s => window.copiedOriginal === s, source));
        await mode("original");
        await dirty(false);
      } else {
        await key("Escape");
        await panel("");
      }
      assert.ok((await field.inputValue()).includes(token), file);
      if(file==="ruby-footnote.jtd") {
        const all=JSON.parse((await exportItem(6,".json")).toString());
        assert.ok(all.metadata);
        assert.match((await exportItem(2,".html")).toString(),/にほんご/);
        await key("Escape");
        await mode("edit");
        assert.match((await exportItem(2,".html")).toString(),/NOTE-A/);
      }
      if(file==="table-cross-page.jtd") {
        await key("Escape");
        await mode("edit");
        const grid=(await exportItem(2,".html")).toString();
        assert.equal((grid.match(/<tr>/g)||[]).length,3);
        assert.ok(grid.includes("border-block-end:none"));
      }
      if(file==="shapes-order.jtd"){
        await key("Escape");
        await mode("edit");
        assert.match((await exportItem(2,".html")).toString(),/<svg /);
        await key("Alt+j");
        await panel("");
        await dirty(false);
      }
    }
    t.diagnostic("JTD, JTT and JTTC controlled samples, immutable original, source JSON and read-only shapes");
  }
  await key("Alt+n");
  await expectText("");
  await page.setViewportSize({width:390,height:760});
  await frames();
  await insert("좁은 창 文字入力");
  await expectText("좁은 창 文字入力");
  await page.waitForFunction(() => {
    const r = document.getElementById("body").getBoundingClientRect();
    return r.x>12 && r.right<window.innerWidth && r.height>=16;
  });
  await page.setViewportSize({width:368,height:360});
  await frames();
  await key("F7");
  await panel("setup");
  await page.mouse.move(180,190);
  await page.mouse.wheel(0,480);
  await page.waitForFunction(() => {
    const field = document.querySelector("#footer");
    const box = field.getBoundingClientRect();
    return box.height>0 && box.top>20 && box.bottom<innerHeight-30 &&
      document.elementFromPoint(box.x+12,box.y+16)===field;
  });
  await key("Escape");
  await panel("");
  await page.setViewportSize({width:1220,height:820});
  await frames();
  // Open a saved ODT before exercising ODT-specific chooser semantics.
  {
    const short=await odtCopy();
    await dirty(false);
    await open(short);
    await expectText("좁은 창 文字入力");
    await insert("A");
  }
  // Simulate the file handle, not the save logic. Never show the OS picker.
  await page.evaluate(() => {
    const state = window.writes = {chosen:0,committed:0};
    const handle = {
      name:"test.odt",
      getFile:async () => state.file,
      isSameEntry:async other => other === handle,
      createWritable:async () => ({
        write:async blob => { state.next=blob; },
        close:async () => {state.file=state.next; state.committed++;},
        abort:async () => {state.next=undefined;}
      })
    };
    window.showSaveFilePicker=async () => {
      if (!state.chosen++) throw new DOMException("Cancelled","AbortError");
      return handle;
    };
  });
  await key("Control+Shift+s");
  await page.waitForFunction(() => window.writes.chosen === 1 && !document.getElementById("body").hidden);
  await dirty(true);
  await key("Control+Shift+s");
  await dirty(false);
  await insert("!");
  await key("Control+s");
  await dirty(false);
  assert.deepEqual(await page.evaluate(()=>[writes.chosen,writes.committed]),[2,2]);
  await page.evaluate(async () => {
    const b = new Uint8Array(await writes.file.arrayBuffer());
    b[b.length-1] ^= 1;
    writes.file=new Blob([b]);
  });
  await insert("?");
  await key("Control+s");
  await field.waitFor({state:"visible"});
  await dirty(true);
  assert.equal(await page.evaluate(()=>writes.committed),2);
  await key("Control+z");
  await dirty(false);
  await key("Alt+n");
  await expectText("");
  await insert("New document");
  await newJtdCopy();
  await key("Control+z");
  assert.equal(await page.evaluate(()=>writes.committed),2);
  t.diagnostic("Short modal scrolling, simulated Save As cancellation, external edit conflict and new document isolation");
  await dirty(false);

  // Recover after a failed WebAssembly response, even if the user drops a
  // new file before startup. The last request wins in both startup and live reads.
  await page.route("**/editor_bg.wasm", route => route.fulfill({
    status:200, contentType:"application/wasm", body:Buffer.from([0])
  }), {times:1});
  await page.reload();
  await page.locator("#iced button").waitFor({state:"visible"});
  await page.evaluate(() => {
    window.dropTestFile = (name, text) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([text], name, {type:"text/plain"}));
      window.dispatchEvent(new DragEvent("drop", {dataTransfer:transfer, cancelable:true}));
    };
    dropTestFile("first.txt", "First request");
    dropTestFile("last.txt", "最新の文書");
  });
  await expectText("最新の文書");
  await page.evaluate(() => {
    const real = File.prototype.arrayBuffer;
    File.prototype.arrayBuffer = function() {
      if (this.name !== "delay.txt") return real.call(this);
      return new Promise(resolve => { window.finishRead = () => resolve(real.call(this)); });
    };
    dropTestFile("delay.txt", "Stale text");
    dropTestFile("chosen.txt", "현재 문서");
  });
  await expectText("현재 문서");
  await page.evaluate(() => finishRead());
  await frames();
  assert.equal(await field.inputValue(), "현재 문서");
  await page.evaluate(() => dropTestFile("delay.txt", "Cancelled text"));
  await key("Escape");
  await page.evaluate(() => finishRead());
  await frames();
  assert.equal(await field.inputValue(), "현재 문서");
  t.diagnostic("Initialization retry, early drops, stale and cancelled reads");
  assert.deepEqual(failures,[]);
});
