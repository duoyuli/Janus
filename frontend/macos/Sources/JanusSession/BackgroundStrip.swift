import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// What the chat's agent runs in the background, above the composer: one line while it runs, whether a turn
/// does or not, that opens to each command with how long it has run and what it wrote last. A command its
/// agent can stop alone has a button of its own, on the line itself when there is only that one.
struct BackgroundStrip: View {
    let run: RecordModel
    let target: SessionTarget
    let running: Served.Session.Background
    /// How much of what the commands wrote is in view where there is little room.
    var least: CGFloat = 80
    @Local private var open = false
    @Local private var foldId = UUID()

    var body: some View {
        let only = running.commands.count == 1 ? running.commands.first : nil
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                FoldLine(open: open) { open.toggle() } label: {
                    Text(verbatim: running.title).fixedSize()
                    if !open, let only {
                        Text(verbatim: only.command).font(.mono).foregroundStyle(Color.dim).lineLimit(1).truncationMode(.tail)
                        RunningFor(since: only.since).font(.note.monospacedDigit()).foregroundStyle(Color.faint)
                    }
                }
                .help(only?.command ?? "")
                .probedButton(running.title, id: foldId) { open.toggle() }
                Spacer(minLength: 0)
                if let only { StopBackground(run: run, target: target, command: only) }
            }
            if open {
                // Long output scrolls in its place, below the conversation's share of the page.
                Yielding(least: least) {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(running.commands) { c in
                            VStack(alignment: .leading, spacing: 4) {
                                HStack(alignment: .firstTextBaseline, spacing: 8) {
                                    Text(verbatim: c.command).font(.mono).foregroundStyle(Color.dim).lineLimit(3).selectable()
                                    RunningFor(since: c.since).font(.note.monospacedDigit()).foregroundStyle(Color.faint)
                                    Spacer(minLength: 0)
                                    if only == nil { StopBackground(run: run, target: target, command: c) }
                                }
                                BackgroundOutput(run: run, target: target, id: c.id, lines: only == nil ? 3 : 10)
                            }
                        }
                    }
                    .padding(.leading, 17)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Stops one command; it goes from the strip once the server says it is over.
private struct StopBackground: View {
    let run: RecordModel
    let target: SessionTarget
    let command: Served.Session.Background.Command
    @Local private var asked = false
    @Local private var buttonId = UUID()

    var body: some View {
        if command.canStop, run.canAct {
            let label = L.text("停止「\(command.command)」")
            Button(L.text("停止"), action: stop).buttonStyle(.textLink).font(.note).fixedSize()
                .disabled(asked).help(label).accessibilityLabel(label)
                .probedButton(label, id: buttonId, enabled: !asked, action: stop)
        }
    }

    private func stop() {
        asked = true
        Task {
            await run.act(.stopBackground(target, id: command.id))
            asked = false
        }
    }
}

/// The last lines a command in the background wrote. Reads the live previews itself, so a frame redraws
/// this and nothing else.
private struct BackgroundOutput: View {
    let run: RecordModel
    let target: SessionTarget
    let id: String
    /// Few where there are several, for all of them to be in view.
    let lines: Int

    var body: some View {
        let output = run.preview[target.label]?.background[id] ?? ""
        if output.isEmpty {
            Text(L.text("还没有输出")).font(.fine).foregroundStyle(Color.faint)
        } else {
            LiveOutput(output: output, lines: lines)
        }
    }
}

/// The last lines of what a command wrote so far, as its own terminal ends: each on one row, so that a long one does not
/// push the newest out of view.
struct LiveOutput: View {
    let output: String
    let lines: Int

    var body: some View {
        let (last, cut) = Self.last(lines, of: output)
        VStack(alignment: .leading, spacing: 2) {
            if cut { Text(L.text("更早的输出没有显示")).font(.fine).foregroundStyle(Color.faint) }
            ForEach(Array(last.enumerated()), id: \.offset) { _, l in
                Text(verbatim: String(l)).font(.mono).foregroundStyle(Color.dim).lineLimit(1).truncationMode(.tail)
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
        .selectable()
    }

    /// The last `count` lines of `output`, and whether there are others before them.
    static func last(_ count: Int, of output: String) -> (lines: [Substring], cut: Bool) {
        // What it wrote ends with the end of its last line.
        let all = (output.last?.isNewline == true ? output.dropLast() : output[...]).split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
        return (all.suffix(count), all.count > count)
    }
}
