import JanusState
import SwiftUI

/// A Markdown file as its window shows it, for `JanusBench`: the view is the module's own.
@MainActor package func measuredDocument(_ store: AppStore, _ text: String) -> some View {
    MarkdownDocumentView(store: store, text: text, file: nil)
}
