import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 推荐, last on a library tab, as the service lists it (`setup_view/recommended.rs`): community
/// skills or MCP servers, each added in one click. A skill is imported from its repository; a server
/// that needs a key opens the MCP editor with all but the key filled in. What the library already
/// has says so.
// @project-doc docs/domains/20261116-resource_library.md#recommended
struct RecommendedSection: View {
    let library: LibraryStore
    let kind: AppStore.LibraryKind
    let query: String
    @Local private var all = false
    @Local private var busy: Set<String> = []

    /// Rows shown before「显示全部」.
    private static let first = 6

    var body: some View {
        let q = query.lowercased()
        let list = library.recommended[kind == .skill ? "skills" : "servers"].array.filter { q.isEmpty || $0["search"].str.contains(q) }
        if !list.isEmpty {
            SettingsBlock(L.text("推荐")) {
                ForEach(all || !q.isEmpty ? list : Array(list.prefix(Self.first)), id: \.self, content: row)
                if q.isEmpty, list.count > Self.first {
                    Button(all ? L.text("收起") : L.text("显示全部 \(list.count) 个")) { all.toggle() }
                        .buttonStyle(.textLink).font(.note).padding(.horizontal, 8).padding(.top, 10)
                }
            }
        }
    }

    private func row(_ r: JSON) -> some View {
        let id = r["id"].str
        return HStack(spacing: 20) {
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 8) {
                    Text(r["title"].str)
                    ForEach(r["tags"].strings, id: \.self) { Tag($0) }
                }
                Text(r["blurb"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            }
            .help(r["byline"].str)
            Spacer(minLength: 0)
            if busy.contains(id) { ProgressView().controlSize(.small) }
            else if r["have"].truthy { Text(L.text("已添加")).font(.note).foregroundStyle(Color.faint) }
            else { Button(L.text("添加")) { add(id) }.buttonStyle(.line).controlSize(.small) }
        }
        .rowGround()
    }

    private func add(_ id: String) {
        busy.insert(id)
        Task {
            await library.addRecommended(kind, id)
            busy.remove(id)
        }
    }
}
