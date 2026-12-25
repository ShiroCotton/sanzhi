// sanzhi-translate: sentence translation with Apple's on-device translator.
// Apple offers it to Swift only, so this is the one part that is not Rust.
// It starts when Option is held and quits after 20 idle seconds. Nothing goes to the internet
// except the one language download that the user starts.
// In: one sentence per line.  Out: T <english> | D (language not downloaded) | E <error>
import AppKit
import SwiftUI
import Translation

let zh = Locale.Language(identifier: "zh-Hans"), en = Locale.Language(identifier: "en")
let download = CommandLine.arguments.contains("--download")
var last = Date()

func say(_ s: String) { print(s.replacingOccurrences(of: "\n", with: " ")); fflush(stdout); last = Date() }

let lines = AsyncStream<String> { c in
    if download { return }
    Thread.detachNewThread { while let l = readLine() { c.yield(l) }; exit(0) }
}

/// Apple's translator sleeps when nobody uses it. While it wakes up, it can say "not installed" for a moment.
func ready() async -> Bool {
    for i in 0..<6 {
        if i > 0 { try? await Task.sleep(for: .milliseconds(250)) }
        if await LanguageAvailability().status(from: zh, to: en) == .installed { return true }
    }
    return false
}

struct Host: View {
    @State private var config: TranslationSession.Configuration?
    @State private var note = "Getting English ready…"
    var body: some View {
        Text(note).font(.system(size: 15)).multilineTextAlignment(.center).frame(width: 320, height: 120).padding(20)
            .task {
                // Wake the translator first. A session that starts while it sleeps breaks at the first sentence.
                if !download { _ = await ready() }
                config = .init(source: zh, target: en)
            }
            .translationTask(config) { s in
                if download {
                    do { try await s.prepareTranslation(); note = "Done. Hold ⌥ on a word to see the whole sentence." }
                    catch { note = "The download did not finish. Try again later." }
                    try? await Task.sleep(for: .seconds(3))
                    exit(0)
                }
                for await l in lines {
                    guard await ready() else { say("D"); continue }
                    do { say("T\t" + (try await s.translate(l)).targetText) } catch { say("E\t\(error.localizedDescription)") }
                }
            }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 360, height: 160), styleMask: download ? [.titled, .closable] : [.borderless], backing: .buffered, defer: false)
w.title = "Sanzhi"
w.contentView = NSHostingView(rootView: Host())
if download { w.center(); w.makeKeyAndOrderFront(nil); app.activate(ignoringOtherApps: true) }
else {
    w.alphaValue = 0; w.ignoresMouseEvents = true; w.orderFrontRegardless()
    Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in if Date().timeIntervalSince(last) > 20 { exit(0) } }
}
app.run()
