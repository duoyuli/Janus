import JanusState
import SwiftUI

/// In a menu, beside 「在这个项目里新建」: straight to a new chat with 接口人 there; nothing without one.
package struct LiaisonItem: View {
    let store: AppStore
    let project: String

    package init(store: AppStore, project: String) {
        self.store = store
        self.project = project
    }

    package var body: some View {
        if let liaison = store.liaison {
            Button(liaison.talk) { store.startsWork?.prepare(liaison, in: project) }
        }
    }
}
