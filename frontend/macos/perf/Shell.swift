import SwiftUI

/// The window and its parts as they are, for `JanusBench`: the views are the module's own.
@MainActor package func measuredSidebar(_ stores: AppStores) -> some View { Sidebar(stores: stores) }

@MainActor package func measuredWindow(_ stores: AppStores) -> some View { MainView(stores: stores) }
