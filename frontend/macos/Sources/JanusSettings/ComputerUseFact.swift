import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// Whether this Agent's sessions can operate this Mac, in the service's words (`computerUse`): what
/// to know or do about it, why it does not work, and getting it again where that helps.
// @project-doc docs/architecture/20261031-runtimes.md#computer_use
struct ComputerUseFact: View {
    let store: AppStore
    let agents: AgentsStore
    let line: JSON
    @Local private var why = false
    /// What the driver knows the button by.
    @Local private var retryId = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                let problem = Problem(line["problem"])
                Text(line["text"].str).foregroundStyle(problem == nil ? Color.primary : Color.you)
                if let problem {
                    Button(L.text("查看原因")) { why.toggle() }
                        .buttonStyle(.textLink)
                        .popover(isPresented: $why, width: Popover.wide) { reason(problem) }
                }
                if line["retry"].truthy {
                    let retry = {
                        why = false
                        Task { await agents.prepareComputerUse() }
                    }
                    Button(L.text("重试")) { _ = retry() }
                        .buttonStyle(.textLink)
                        .probedButton(L.text("重试"), id: retryId, action: { _ = retry() })
                }
            }
            Text(line["note"].str).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func reason(_ problem: Problem) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            ProblemView(problem: problem, store: store)
            Button(L.text("查看日志")) {
                DocumentWindow.open(store, path: "computer-use.log", title: L.text("操作电脑的程序日志"), source: store.runtimeLog("computer-use"))
            }
            .buttonStyle(.textLink)
        }
    }
}
