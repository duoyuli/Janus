import AppKit
import JanusBase
import JanusDesign
import JanusProjects
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import JanusWire
import SwiftUI

/// The window: the sidebar, and beside it the page it opened, in a pane of its own under its bar.
/// Settings take the whole window while they show. Laid out by hand, not a split view: the bar over
/// the page and the sidebar's top row take the title bar's place.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
struct MainView: View {
    let stores: AppStores
    /// The demonstration these pages show, if they are its (`TourView`).
    var tour: Tour?
    private var store: AppStore { stores.root }
    private var side: SidebarModel { stores.sidebar }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            HStack(spacing: 0) {
                if side.open {
                    Sidebar(stores: stores)
                        .probedPage(.sidebar)
                        .tourSpot(.sidebar, store.tourStage)
                        .tourLayer(tour, card: false)
                        .transition(reduceMotion ? .opacity : .move(edge: .leading))
                }
                page
                    .environment(\.sidebarToggle, reopen)
                    .detailPage()
                    .probedPage(.page)
                    .padding(8).padding(.leading, side.open ? -8 : 0)
                    .background(alignment: .top) { Color.clear.frame(height: 42).contentShape(Rectangle()).gesture(WindowDragGesture()) }
                    .tourLayer(tour, card: true)
            }
            // The page underneath keeps its place; closing settings shows it as it was.
            .opacity(store.showingSettings ? 0 : 1)
            .allowsHitTesting(!store.showingSettings)
            .accessibilityHidden(store.showingSettings)
            if store.showingSettings {
                SettingsView(store: store, agents: stores.agents, hostEnv: stores.hostEnv, library: stores.library) {
                    StewardSettingsView(store: store, steward: stores.steward)
                }
                .transition(.opacity)
            }
        }
        .background(WindowGround())
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { [side] in side.window = $0 }
        .ignoresSafeArea()
        .animation(Motion.quick(reduceMotion), value: store.showingSettings)
        .animation(Motion.quick(reduceMotion), value: side.open)
        // What the app tells the person comes in at the top right, above the settings too, never
        // over what they are working on below. Only the notice is animated, not the window under it.
        // What went wrong stays under it until it is closed (`ProblemStack`).
        .overlay(alignment: .topTrailing) {
            VStack(alignment: .trailing, spacing: 8) {
                if let t = store.toast {
                    Toast(text: t) { store.toast = nil }
                        .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
                }
                ProblemStack(store: store)
                    .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
            }
            .padding(.top, 54).padding(.trailing, 20)
            .animation(Motion.quick(reduceMotion), value: store.toast)
            .animation(Motion.quick(reduceMotion), value: store.problems)
        }
        // Every form sheet, one at a time (`AppSheet`).
        .sheet(item: Binding(get: { store.sheet }, set: { if $0 == nil { store.closeSheet() } })) { sheet in
            SheetRouter(stores: stores, sheet: sheet)
        }
        .disclosureGroupStyle(.row)
    }

    /// What a page's bar offers while the sidebar is away.
    private var reopen: (@MainActor () -> Void)? {
        if side.open { return nil }
        return { [side] in side.open = true }
    }

    @ViewBuilder private var page: some View {
        switch store.screen {
        case .start(let place):
            // A Janus without a project starts with one; what is asked for in a place of its own opens there.
            if place == .anywhere && store.projects.isEmpty { FirstView(stores: stores) }
            else { StartView(store: store, start: stores.start, place: place) }
        case .inbox:
            InboxView(stores: stores)
        case .steward:
            StewardView(store: store, steward: stores.steward)
        case .project(let id):
            if let p = store.project(id) { ProjectView(stores: stores, project: p).id(id) } else { RemovedProjectView(store: store, project: id).id(id) }
        case .loops(let id):
            if let p = store.project(id) { LoopsView(store: store, loops: stores.loops, project: p).id(id) } else { RemovedProjectView(store: store, project: id).id(id) }
        case .memory(let id):
            if let p = store.project(id) { MemoryView(store: store, memory: stores.memory, project: p).id(id) } else { RemovedProjectView(store: store, project: id).id(id) }
        case .run, .solo:
            if let run = store.run { RecordPage(run: run, loops: stores.loops, memory: stores.memory) }
        case nil:
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}
