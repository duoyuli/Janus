import JanusState
import SwiftUI

/// In a menu, beside 「在这个项目里新建」: straight to a new chat with 项目主控 there; nothing without one.
package struct ProjectHubItem: View {
    let store: AppStore
    let project: String

    package init(store: AppStore, project: String) {
        self.store = store
        self.project = project
    }

    package var body: some View {
        if let projectHub = store.projectHub {
            Button(projectHub.talk) { store.startsWork?.prepare(projectHub, in: project) }
        }
    }
}
