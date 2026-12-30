import AppKit

// Never post system-wide events. The parent closes stdin on interruption.
signal(SIGINT, SIG_IGN)
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let window = NSWindow(
  contentRect: NSRect(x: 80, y: 80, width: 560, height: 140),
  styleMask: [.titled], backing: .buffered, defer: false)
window.title = "Nihime · IME benchmark"
let view = NSTextView(frame: window.contentView!.bounds)
view.isRichText = false
view.isAutomaticTextReplacementEnabled = false
view.isAutomaticSpellingCorrectionEnabled = false
window.contentView = view
app.finishLaunching()
let context = view.inputContext!
let sources = context.keyboardInputSources ?? []
func log(_ text: String) { FileHandle.standardError.write(Data((text + "\n").utf8)) }
func waitFor(_ seconds: Double) {
  let end = Date(timeIntervalSinceNow: seconds)
  while Date() < end {
    if let event = app.nextEvent(matching: .any, until: end, inMode: .default, dequeue: true) {
      app.sendEvent(event)
    }
  }
}
// The writing protocol stays local to this window. Only exact marked text
// may receive Return, after the parent journals the pending confirmation.
struct WritingStep: Decodable {
  let i: Int
  let keys, prefix, reading, gold: String
}

func send(_ fields: [String: Any]) throws {
  let data = try JSONSerialization.data(withJSONObject: fields)
  print(String(decoding: data, as: UTF8.self))
  fflush(stdout)
}

func writing(confirm: Bool, press: (Character) throws -> Void, check: () throws -> Void) throws {
  var next: Int?
  view.allowsUndo = false
  while let line = readLine() {
    let step = try JSONDecoder().decode(WritingStep.self, from: Data(line.utf8))
    guard step.i >= 0, step.i < 1250, next == nil || step.i == next,
      (1...96).contains(step.keys.utf8.count), step.prefix.utf8.count <= 16_000,
      step.keys.allSatisfy({ "abcdefghijklmnopqrstuvwxyz'-.,/[]".contains($0) }),
      !step.reading.isEmpty, !step.gold.isEmpty,
      step.gold.unicodeScalars.allSatisfy({ (0x4E00...0x9FFF).contains($0.value) || $0 == "々" })
    else { throw Failure.request }
    try check()
    guard !view.hasMarkedText() else { throw Failure.composition }
    let prefix = step.prefix
    let old = view.string
    if prefix.utf8.starts(with: old.utf8) {
      view.replaceCharacters(in: NSRange(location: old.utf16.count, length: 0),
                             with: String(prefix.dropFirst(old.count)))
    } else {
      view.string = prefix
    }
    let caret = prefix.utf16.count
    view.setSelectedRange(NSRange(location: caret, length: 0))
    guard view.string.utf8.elementsEqual(prefix.utf8) else { throw Failure.prefix }
    func marked() throws -> String {
      try check()
      let text = view.string
      let range = view.markedRange()
      guard view.hasMarkedText(), range.location == caret, range.length > 0,
        NSMaxRange(range) == text.utf16.count, text.utf8.starts(with: prefix.utf8)
      else { throw Failure.composition }
      return String(text.dropFirst(prefix.count))
    }
    for c in step.keys { try press(c) }
    waitFor(0.06)
    let before = try marked()
    let preedit = before == step.reading ? "reading" :
      before.unicodeScalars.allSatisfy({ (0x3041...0x3096).contains($0.value) || $0 == "ー" })
      ? "otherKana" : "converted"
    var seen = Set<String>()
    var rank = 0
    for slot in 1...(confirm ? 10 : 1) {
      try press(" ")
      waitFor(slot == 1 ? 0.12 : 0.04)
      let word = try marked()
      seen.insert(word)
      if word == step.gold {
        rank = slot
        break
      }
    }
    let commit = confirm && rank > 0
    var returns = 0
    if commit {
      guard try marked() == step.gold else { throw Failure.composition }
      try send(["ready": step.i, "rank": rank, "pre": preedit, "seen": seen.count])
      guard readLine() == "return \(step.i)" else { throw Failure.request }
      let wanted = prefix + step.gold
      // A Return can close the candidate panel while the chosen text is
      // still marked. Never press it again after the composition ends.
      for _ in 0..<2 {
        guard try marked() == step.gold else { throw Failure.composition }
        try press("\r")
        returns += 1
        waitFor(0.06)
        if view.hasMarkedText() { waitFor(0.16) }
        if step.i < 5 || !view.string.utf8.elementsEqual(wanted.utf8) {
          log("step=\(step.i) return=\(returns) marked=\(view.hasMarkedText())"
              + " length=\(view.markedRange().length) delta=\(view.string.utf16.count-wanted.utf16.count)"
              + " exact=\(view.string.utf8.elementsEqual(wanted.utf8))")
        }
        if !view.hasMarkedText() { break }
      }
      guard !view.hasMarkedText(), view.string.utf8.elementsEqual(wanted.utf8)
      else { throw Failure.confirmation }
    } else {
      // Escape cancels the conversion. Verify that the original prefix survives.
      for _ in 0..<3 {
        if !view.hasMarkedText() { break }
        try press("\u{1b}")
        waitFor(0.02)
      }
      guard !view.hasMarkedText(), view.string.utf8.elementsEqual(prefix.utf8)
      else { throw Failure.cancellation }
    }
    try check()
    try send(["i": step.i, "rank": rank, "commit": commit, "seen": seen.count,
              "pre": preedit, "returns": returns])
    next = step.i + 1
  }
}

func run() throws {
  let args = CommandLine.arguments
  guard args.count != 1 else {
    print(sources)
    return
  }
  let target = args[1]
  let replay = args.count == 3 && ["--writing", "--writing-confirm"].contains(args[2])
  guard args.count == 2 || (replay && target == "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese")
  else { throw Failure.source }
  guard sources.contains(target) else { throw Failure.source }
  window.makeKeyAndOrderFront(nil)
  window.makeFirstResponder(view)
  for _ in 0..<4 {
    app.activate(ignoringOtherApps: true)
    window.makeKey()
    waitFor(0.35)
    if app.isActive && window.isKeyWindow { break }
  }
  guard app.isActive && window.isKeyWindow else { throw Failure.focus }
  guard let original = context.selectedKeyboardInputSource else { throw Failure.source }
  defer {
    if view.hasMarkedText() { view.unmarkText() }
    context.discardMarkedText()
    if context.selectedKeyboardInputSource == target {
      context.selectedKeyboardInputSource = original
    }
    waitFor(0.15)
    log("restored=\(context.selectedKeyboardInputSource == original)")
    window.orderOut(nil)
  }
  context.selectedKeyboardInputSource = target
  context.activate()
  waitFor(1.0)
  log("active=\(app.isActive) source=\(context.selectedKeyboardInputSource ?? "-")")
  var codes = Dictionary(
    uniqueKeysWithValues: zip(
      "asdfhgzxcv bqwertyuiopljknm'-.,/[]",
      [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 49, 11, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 37, 38, 40,
        45, 46, 39, 27, 47, 43, 44, 33, 30,
      ] as [UInt16]))
  if replay {
    codes["\r"] = 36
    codes["\u{1b}"] = 53
  }
  func check() throws {
    guard app.isActive, window.isKeyWindow, window.firstResponder === view,
      context.selectedKeyboardInputSource == target else { throw Failure.focus }
  }
  func press(_ c: Character) throws {
    if replay { try check() }
    guard context.selectedKeyboardInputSource == target, window.isKeyWindow,
      let code = codes[c],
      let cg = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
      let e = NSEvent(cgEvent: cg)
    else { throw Failure.key }
    window.sendEvent(e)
    waitFor(0.008)
  }
  if replay {
    try writing(confirm: args[2] == "--writing-confirm", press: press, check: check)
    return
  }
  while let line = readLine() {
    let fields = line.components(separatedBy: "\t")
    guard fields.count == 3, fields[0].utf8.count <= 96, !fields[0].isEmpty else {
      throw Failure.key
    }
    let left = fields[1]
    let right = fields[2]
    view.string = left + right
    view.setSelectedRange(NSRange(location: left.utf16.count, length: 0))
    for c in fields[0] { try press(c) }
    waitFor(0.06)
    let composed = view.hasMarkedText()
    let start = ProcessInfo.processInfo.systemUptime
    if composed { try press(" ") }
    let elapsed = Int((ProcessInfo.processInfo.systemUptime - start) * 1_000_000)
    waitFor(0.12)
    let current = view.string
    let ok =
      composed && view.hasMarkedText() && current.hasPrefix(left) && current.hasSuffix(right)
      && current.count > left.count + right.count
    let word = String(current.dropFirst(left.count).dropLast(right.count))
    let result: [String: Any] = [
      "candidates": ok ? [word] : [], "us": elapsed,
      "failure": ok ? NSNull() as Any : "composition",
    ]
    let data = try JSONSerialization.data(withJSONObject: result)
    print(String(decoding: data, as: UTF8.self))
    fflush(stdout)
    if view.hasMarkedText() { view.unmarkText() }
    context.discardMarkedText()
    waitFor(0.02)
  }
}
enum Failure: Error { case key, source, focus, request, composition, prefix, cancellation, confirmation }
do { try run() } catch {
  log("Failed: \(error)")
  exit(1)
}
