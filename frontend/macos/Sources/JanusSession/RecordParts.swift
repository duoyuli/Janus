import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// The design's parts that read the open record or the store: its stored images, and where the
// thumbnails show their pictures large.

/// Images stored with a run (a goal's, a message's), shown small, read from the service
/// (`GET /api/runs/{id}/image`); a click shows one large.
package struct StoredImages: View {
    let run: RecordModel
    let paths: [String]
    var size: CGFloat = 72

    package init(run: RecordModel, paths: [String], size: CGFloat = 72) {
        self.run = run
        self.paths = paths
        self.size = size
    }
    package var body: some View {
        if !paths.isEmpty {
            HStack(spacing: 6) {
                ForEach(paths, id: \.self) { p in
                    let url = run.imageURL(p)
                    ServedImage(url: url, size: size, label: L.text("图片 \((p as NSString).lastPathComponent)"), file: p) { [store = run.store] in
                        await store.picture(url)
                    }
                }
            }
        }
    }
}

/// `content` with the thumbnails in it able to show their pictures large (`AppStore.largeImage`):
/// the main window's pages and each document window. It reads which picture shows in its own body,
/// so the thumbnails below hear of every change (a document window's root is made only once).
package struct LargeImages<Content: View>: View {
    let store: AppStore
    @ViewBuilder let content: Content

    package init(store: AppStore, @ViewBuilder content: () -> Content) {
        self.store = store
        self.content = content()
    }

    package var body: some View {
        let shown = store.largeImage
        content.environment(\.shownLarge, Binding(get: { shown }, set: { store.largeImage = $0 }))
    }
}
