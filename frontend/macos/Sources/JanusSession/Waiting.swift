import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Messages sent to this session that have not reached the agent yet, newest last: when each goes in, and what the
/// person can still do to it, as the server says (`backend/crates/janus-view/src/waiting.rs`).
struct WaitingTray: View {
    let run: RecordModel
    let target: SessionTarget
    let pending: [Served.Session.Pending]
    /// A message came back into the composer, to be changed there.
    let edited: () -> Void
    /// What was asked of a message and not seen yet in what the server shows, by its id: a button clicked twice asks once.
    @Local private var asked: [String: Served.Session.WaitingAct] = [:]
    /// Taken out of the queue: out of view at once, not when the view is next read.
    @Local private var gone: Set<String> = []
    @Local private var buttonsId = UUID()

    var body: some View {
        let waiting = pending.filter { !gone.contains($0.id) }
        if !waiting.isEmpty {
            Yielding {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(waiting, id: \.id) { row($0) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(L.text("待发送 \(waiting.count)"))
        }
    }

    /// One line while the words have room beside the buttons, else the words over them.
    private func row(_ m: Served.Session.Pending) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) {
                when(m)
                words(m).frame(minWidth: 140, idealWidth: 140, maxWidth: .infinity, alignment: .leading)
                buttons(m)
            }
            VStack(alignment: .leading, spacing: 2) {
                words(m).frame(maxWidth: .infinity, alignment: .leading)
                HStack(spacing: 8) { when(m); Spacer(minLength: 0); buttons(m) }
            }
        }
        .font(.note)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(verbatim: "\(m.label), \(m.text)"))
    }

    private func when(_ m: Served.Session.Pending) -> some View {
        HStack(spacing: 6) {
            if m.delivery == .pending { ProgressView().controlSize(.mini) }
            Text(verbatim: m.label).foregroundStyle(m.tone.needsPerson ? Color.you : .faint).lineLimit(1)
        }
    }

    private func words(_ m: Served.Session.Pending) -> some View {
        HStack(spacing: 6) {
            StoredImages(run: run, paths: m.images, size: 20)
            if !m.text.isEmpty { Text(verbatim: m.text).foregroundStyle(Color.dim).lineLimit(2).help(m.text) }
        }
    }

    private func buttons(_ m: Served.Session.Pending) -> some View {
        HStack(spacing: 2) {
            ForEach(m.acts, id: \.act) { b in
                let free = asked[m.id] == nil
                Button(b.label) { perform(b.act, on: m) }
                    .buttonStyle(.option).help(b.help).disabled(!free)
                    .probedButton("\(b.label) \(m.text)", id: buttonsId, enabled: free) { perform(b.act, on: m) }
            }
        }
        .fixedSize()
    }

    private func perform(_ act: Served.Session.WaitingAct, on m: Served.Session.Pending) {
        guard asked[m.id] == nil else { return }
        asked[m.id] = act
        Task {
            let done = switch act {
            case .sendNow: await run.act(.sendNow(target, id: m.id))
            case .edit, .delete: await run.act(.unsend(target, id: m.id))
            }
            // Turned down (it went in meanwhile): the server said why, and what shows next says where it is.
            guard done else { asked[m.id] = nil; return }
            guard act != .sendNow else { return }
            gone.insert(m.id)
            if act == .edit {
                await run.putBack(m.text, images: m.images, in: target)
                edited()
            }
        }
    }
}

extension RecordModel {
    /// The words and images of a message the person took back, in the composer of `target` to change and send again;
    /// anything typed there meanwhile stays after them.
    func putBack(_ text: String, images: [String], in target: SessionTarget) async {
        var pics: [PastedImage] = []
        for path in images {
            let data = await store.picture(imageURL(path))
            if let p = Attach.prepare(data, name: (path as NSString).lastPathComponent) { pics.append(p) }
        }
        let typed = sessionDrafts[target] ?? ""
        sessionDrafts[target] = typed.isEmpty ? text : text + "\n" + typed
        sessionImages[target] = Array((pics + (sessionImages[target] ?? [])).prefix(Attach.maxImages))
    }
}
