import AppKit
@testable import JanusDesign
import Network
import Testing

/// The service's page (`janus_artifact_kit::diagram::page`) with `library` in it, its own one by default.
private func servedPage(library: String? = nil) throws -> String {
    let kit = checkout.appendingPathComponent("backend/crates/janus-artifact-kit")
    let page = try String(contentsOf: kit.appendingPathComponent("page/diagram.html"), encoding: .utf8)
    let script = try library ?? {
        let unzip = Process(), out = Pipe()
        unzip.executableURL = URL(fileURLWithPath: "/usr/bin/gunzip")
        unzip.arguments = ["-c", kit.appendingPathComponent("libs/mermaid.js.gz").path]
        unzip.standardOutput = out
        try unzip.run()
        return String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    }()
    let parts = page.components(separatedBy: "{{library}}")
    try #require(parts.count == 2)
    return parts[0] + script + parts[1]
}

/// A page that does what it is told: how wide the picture is said to be, or a way to go wrong.
private let told = """
<script>async function draw(source) {
  if (source === "never") await new Promise(() => {});
  if (source === "forever") for (;;) {}
  if (source === "wrong") throw new Error("no");
  return source === "nothing" ? null : { width: Number(source), height: 10 };
}</script>
"""

@Test func aMermaidBlockIsADiagramOnceItIsWhole() {
    let drawn = "graph TD\n  A --> B"
    #expect(MDDoc.parse("看\n\n```mermaid\n\(drawn)\n```\n\n好") == [.para("看"), .diagram(drawn), .para("好")])
    #expect(MDDoc.parse("~~~Mermaid\n\(drawn)\n~~~") == [.diagram(drawn)])
    #expect(MDDoc.parse("- 一\n  ```mermaid\n  \(drawn.replacingOccurrences(of: "\n", with: "\n  "))\n  ```") == [.list(ordered: false, start: 0, items: [.init(checked: nil, blocks: [.para("一"), .diagram(drawn)])])])
    // Still being written, or of another language.
    #expect(MDDoc.parse("```mermaid\n\(drawn)") == [.code(lang: "mermaid", text: drawn)])
    #expect(MDDoc.parse("```mermaid\n\(drawn)\n``") == [.code(lang: "mermaid", text: drawn + "\n``")])
    #expect(MDDoc.parse("```text\n\(drawn)\n```") == [.code(lang: "text", text: drawn)])
}

@MainActor @Suite(.serialized) struct DiagramTests {
    @Test func whatTheLibraryReadsIsDrawnAndTheRestIsNot() async throws {
        let page = try servedPage(), painter = DiagramPainter(patience: .seconds(60))
        painter.reads { page }
        let flow = "graph LR\n  A[收到消息] --> B{要改代码？}\n  B -->|要| C[开副本]\n  B -->|不要| D[直接回答]"
        #expect(painter.drawn(flow, dark: false) == nil)
        let light = try #require(await painter.draw(flow, dark: false)), dark = try #require(await painter.draw(flow, dark: true))
        #expect(light.size == dark.size && light.pdf != dark.pdf && light.size.width > 200)
        #expect(painter.drawn(flow, dark: false)?.pdf == light.pdf)
        let image = try #require(light.png().flatMap { NSBitmapImageRep(data: $0) })
        #expect(image.pixelsWide == Int(light.size.width * 3))

        // Taller than the web view: its last box is in the picture too.
        let tall = try #require(await painter.draw("graph TD\n" + (1...30).map { "  N\($0) --> N\($0 + 1)" }.joined(separator: "\n"), dark: false))
        #expect(tall.size.height > 1500)
        let bitmap = try #require(tall.png().flatMap { NSBitmapImageRep(data: $0) })
        let bottom = (bitmap.pixelsHigh * 97 / 100 ..< bitmap.pixelsHigh).contains { y in
            stride(from: 0, to: bitmap.pixelsWide, by: 2).contains { (bitmap.colorAt(x: $0, y: y)?.brightnessComponent ?? 1) < 0.9 }
        }
        #expect(bottom, "nothing is drawn at the end of \(tall.size)")

        for bad in ["graph TD\n  A -->", "不是图", "graph TD\n  A[\"<img src='https://example.com/a.png'/>\"] --> ", "", " \n", String(repeating: "a", count: DiagramPainter.longest + 1)] {
            #expect(await painter.draw(bad, dark: false) == nil, "\(bad.prefix(40))")
        }
        #expect(await painter.draw("sequenceDiagram\n  甲->>乙: 你好", dark: false) != nil, "one that cannot be drawn spoils nothing")
    }

    /// How many times `work`, given the address of a server here, had something connect to it.
    private func connections(_ work: (String) async throws -> Void) async throws -> Int {
        let server = try NWListener(using: .tcp, on: .any), (asked, ask) = AsyncStream.makeStream(of: Void.self)
        server.newConnectionHandler = { $0.cancel(); ask.yield() }
        let (ready, isReady) = AsyncStream.makeStream(of: Void.self)
        server.stateUpdateHandler = { if $0 == .ready { isReady.yield() } }
        server.start(queue: .global())
        defer { server.cancel() }
        for await _ in ready { break }
        try await work("http://127.0.0.1:\(try #require(server.port?.rawValue))/")
        try await Task.sleep(for: .milliseconds(300))
        ask.finish()
        var times = 0
        for await _ in asked { times += 1 }
        return times
    }

    /// What an agent writes to get out of the diagram: markup, links, settings of its own and styles run nothing, load nothing and lead nowhere.
    @Test func aDiagramWrittenToGetOutDoesNot() async throws {
        let page = try servedPage(), painter = DiagramPainter(patience: .seconds(60))
        painter.reads { page }
        let state = { try await painter.web?.view?.evaluateJavaScript("String(window.got) + ' ' + location.href + ' ' + document.querySelectorAll('script, iframe').length") as? String }
        #expect(await painter.draw("graph TD\n  A --> B", dark: false) != nil)
        let before = try #require(try await state())
        #expect(before.hasPrefix("undefined about:blank "))
        let times = try await connections { at in
            let out = "<img src='\(at)a.png' onerror='window.got=1'><img src='file:///etc/hosts' onload='window.got=1'><script>window.got=1</script><iframe src='\(at)'></iframe>"
            let loose = "%%{init: {\"securityLevel\": \"loose\", \"flowchart\": {\"htmlLabels\": true}, \"themeCSS\": \"* { background: url(\(at)b.png) } @import url(\(at)c.css);\"}}%%\n"
            for source in ["graph TD\n  A[\"\(out)\"] --> B", loose + "graph TD\n  A[\"\(out)\"] --> B", loose + "graph TD\n  A --> B\n  click A href \"\(at)\" _self\n  click B call alert()",
                           "graph TD\n  A --> B\n  style A fill:url(\(at)d.png)\n  classDef x background:url(\(at)e.png)\n  class B x",
                           "graph TD\n  A@{ img: \"\(at)f.png\", label: \"图\", w: 60, h: 60 } --> B", "---\nconfig:\n  securityLevel: loose\n  fontFamily: \"x; background: url(\(at)g.png)\"\n---\ngraph TD\n  A[\"\(out)\"]",
                           "sequenceDiagram\n  participant A\n  link A: 看 @ \(at)\n  A->>A: \(out)"] {
                _ = await painter.draw(source, dark: false)
                let now = try await state()
                #expect(now == before, "\(source.prefix(60))")
            }
            #expect(await painter.draw("graph TD\n  A --> B", dark: false) != nil, "the page is as it was")
        }
        #expect(times == 0)
    }

    /// The page asks the network for nothing and goes nowhere, whatever runs in it.
    @Test func thePageReachesNothing() async throws {
        let times = try await connections { at in
            let page = try servedPage(library: """
            globalThis.mermaid = { run: async () => {
              const box = document.querySelector(".mermaid"), at = "\(at)";
              const image = new Promise((done) => { const i = new Image(); i.onload = i.onerror = done; i.src = at; });
              const got = await fetch(at, { mode: "no-cors" }).then(() => true, () => false);
              const script = document.createElement("script"); script.src = at; document.body.append(script);
              const frame = document.createElement("iframe"); frame.src = at; document.body.append(frame);
              window.open(at);
              await image;
              if (box.textContent === "go") location.href = at;
              box.innerHTML = `<svg width="${got ? 10 : 20}" height="10"></svg>`;
            } };
            """)
            let painter = DiagramPainter()
            painter.reads { page }
            #expect(await painter.draw("stay", dark: false)?.size.width == 20)
            _ = await painter.draw("go", dark: false)
            #expect(await painter.draw("after", dark: false)?.size.width == 20, "the page is still there")
        }
        #expect(times == 0)
    }

    @Test func oneThatTakesForeverIsGivenUpAndTheNextIsDrawn() async {
        let painter = DiagramPainter(patience: .milliseconds(1500))
        painter.reads { told }
        for (source, width) in [("20", 20), ("never", nil), ("30", 30), ("forever", nil), ("40", 40), ("wrong", nil), ("nothing", nil), ("99999", nil), ("50", 50)] as [(String, CGFloat?)] {
            #expect(await painter.draw(source, dark: false)?.size.width == width, "\(source)")
        }
    }

    /// A page that never comes back is not left at work: its process would take a whole core until the app quits.
    @Test func thePageGivenUpOnIsGone() async throws {
        let painter = DiagramPainter(patience: .seconds(2))
        painter.reads { told }
        #expect(await painter.draw("20", dark: false) != nil)
        weak let view = painter.web?.view
        let process = try #require(view?.value(forKey: "_webProcessIdentifier") as? pid_t)
        try #require(kill(process, 0) == 0)
        #expect(await painter.draw("forever", dark: false) == nil)
        for _ in 0..<100 where view != nil || kill(process, 0) == 0 { try await Task.sleep(for: .milliseconds(100)) }
        #expect(view == nil && kill(process, 0) != 0)
    }

    /// Too slow once says nothing about the picture, as with the Mac asleep meanwhile; twice, it is not tried again.
    @Test func whatWasTooSlowOnceIsTriedOnceMore() async {
        let painter = DiagramPainter(patience: .milliseconds(1500))
        painter.reads { told }
        for patience in [true, true, false] {
            let from = ContinuousClock.now
            #expect(await painter.draw("never", dark: false) == nil)
            #expect((from.duration(to: .now) > .milliseconds(1400)) == patience)
        }
    }

    /// Without the page nothing is drawn, and it is asked for again; with nothing to draw it is let go of.
    @Test func thePageIsAskedForWhenItIsNeeded() async throws {
        let painter = DiagramPainter(idle: .milliseconds(200))
        #expect(await painter.draw("20", dark: false) == nil)
        var asked = 0
        painter.reads { @MainActor in asked += 1; return asked == 1 ? nil : told }
        #expect(await painter.draw("20", dark: false) == nil)
        #expect(await painter.draw("20", dark: false) != nil && asked == 2)
        #expect(await painter.draw("30", dark: false) != nil && asked == 2)
        try await Task.sleep(for: .milliseconds(600))
        #expect(await painter.draw("30", dark: false) != nil && asked == 2, "kept")
        #expect(await painter.draw("40", dark: false) != nil && asked == 3)
    }

    /// Many at once are drawn one after another; those no longer looked at are not.
    @Test func theLineGoesOnWithoutTheOnesThatLeft() async {
        let painter = DiagramPainter()
        painter.reads { told }
        let all = (1...20).map { n in Task { await painter.draw("\(n)", dark: false)?.size.width } }
        await Task.yield()
        for n in stride(from: 2, to: 20, by: 2) { all[n].cancel() }
        #expect(await all[19].value == 20)
        #expect(painter.drawn("5", dark: false) == nil && painter.drawn("6", dark: false) != nil)
    }
}
