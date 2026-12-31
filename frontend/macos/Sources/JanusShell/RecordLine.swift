import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// A task or a chat in a page's list: who does it, what it is, where it came from, how it stands.
struct RecordLine: View {
    let store: AppStore
    let record: RecordRow
    /// Names its project too: a list across projects.
    var project = false

    var body: some View {
        if store.renaming == .init(record.id, in: .page) {
            RenameField(title: record.title, commit: { t in Task { await store.rename(record.id, owner: record.owner, to: t) } }, cancel: { store.renaming = nil })
                .padding(.vertical, 5)
        } else {
            Line(action: { store.open(.record(record.id, record.owner)) }) {
                PeopleDots(record.people, pace: record.pace)
            } content: {
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(record.title).lineLimit(1)
                        if project, let name = record.projectName { Text(name).font(.note).foregroundStyle(Color.faint) }
                    }
                    if let from = record.from { Text(from).foregroundStyle(Color.faint).fixedSize() }
                }
            } trail: {
                Faces(record.people, size: 18, most: 4)
                Text(record.time).font(.note).fontWeight(record.waiting > 0 ? .semibold : .regular)
                    .foregroundStyle(record.waiting > 0 ? Color.you : .faint)
                    .frame(minWidth: 64, alignment: .trailing)
            }
            .help(record.label.0)
            .contextMenu { RecordMenu(store: store, record: record, list: .page) }
        }
    }
}

extension RecordRow {
    /// Who started it, when that was not the person.
    var from: String? {
        switch origin {
        case .loop: L.text("来自值班")
        case .steward: L.text("来自管家")
        case .chat: L.text("来自对话")
        case .user, nil: nil
        }
    }
}

/// What can be done to a task or a chat from a list.
struct RecordMenu: View {
    let store: AppStore
    let record: RecordRow
    let list: AppStore.Renaming.List
    @Environment(\.reveal) private var reveal

    var body: some View {
        Button(L.text("重命名")) { store.renaming = .init(record.id, in: list) }
        if let id = record.project, store.project(id) != nil {
            Button(L.text("在这个项目里新建")) { store.open(.start(.project(id))) }
            ProjectHubItem(store: store, project: id)
        }
        if !record.folder.isEmpty { Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: record.folder)) } }
        Divider()
        Button(L.text("删除…"), role: .destructive) {
            Task { await store.deleteRecord(record.id, owner: record.owner, title: record.title, project: record.projectName, allowed: record.delete) }
        }
    }
}

/// What can be done to a project from anywhere.
struct ProjectMenu: View {
    let stores: AppStores
    let project: Project
    private var store: AppStore { stores.root }
    @Environment(\.reveal) private var reveal

    var body: some View {
        Button(L.text("项目设置…")) { store.show(.project(project)) }
        Button(L.text("项目记忆")) { store.open(.memory(project.id)) }
        Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: project.path)) }
        Divider()
        MoveProject(model: stores.sidebar, id: project.id)
        Divider()
        Button(L.text("删除项目…"), role: .destructive) { Task { _ = await store.delete(project) } }
    }
}

/// Moves a project one place in the sidebar's list, where there is one.
struct MoveProject: View {
    let model: SidebarModel
    let id: String

    var body: some View {
        Button(L.text("上移")) { model.move(id, by: -1) }.disabled(!model.canMove(id, by: -1))
        Button(L.text("下移")) { model.move(id, by: 1) }.disabled(!model.canMove(id, by: 1))
    }
}
