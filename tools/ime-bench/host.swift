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
func run() throws {
  guard CommandLine.arguments.count == 2 else {
    print(sources)
    return
  }
  let target = CommandLine.arguments[1]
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
  let codes = Dictionary(
    uniqueKeysWithValues: zip(
      "asdfhgzxcv bqwertyuiopljknm'-.,/[]",
      [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 49, 11, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 37, 38, 40,
        45, 46, 39, 27, 47, 43, 44, 33, 30,
      ] as [UInt16]))
  func press(_ c: Character) throws {
    guard context.selectedKeyboardInputSource == target, window.isKeyWindow,
      let code = codes[c],
      let cg = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
      let e = NSEvent(cgEvent: cg)
    else { throw Failure.key }
    window.sendEvent(e)
    waitFor(0.008)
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
enum Failure: Error { case key, source, focus }
do { try run() } catch {
  log("Failed: \(error)")
  exit(1)
}
