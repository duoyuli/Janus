import AppKit
import JanusBase
import JanusDesign
import JanusProjects
import JanusSession
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import JanusWire
import SwiftUI

/// The window: the sidebar, and beside it the page it opened, in a pane of its own under its bar.
/// Settings take the whole window while they show. Laid out by hand, not a split view: the bar over
/// the page and the sidebar's top row take the title bar's place.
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
            // The page underneath keeps its place; closing settings shows it as it was. Clicks do not reach it, as the settings
            // cover it: to say so with `allowsHitTesting` had SwiftUI go through all of it, half of what opening them took.
            .opacity(store.showingSettings ? 0 : 1)
            .accessibilityHidden(store.showingSettings)
            if store.showingSettings {
                SettingsView(store: store, agents: stores.agents, hostEnv: stores.hostEnv, library: stores.library) {
                    StewardSettingsView(store: store, steward: stores.steward)
                }
                .overOthers()
                .transition(.opacity)
            }
        }
        .background(Color.base)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { [side] in side.window = $0 }
        .ignoresSafeArea()
        .animation(Motion.quick(reduceMotion), value: store.showingSettings)
        .animation(Motion.quick(reduceMotion), value: side.open)
        // What the app tells the person comes in at the top right, above the settings too, never
        // over what they are working on below. Only the notice is animated, not the window under it.
        // What went wrong stays under it until it is closed; a sheet shows its own.
        .overlay(alignment: .topTrailing) {
            WindowNotices(store: store).padding(.top, 54).padding([.trailing, .bottom], 20)
        }
        // Every form sheet, one at a time (`AppSheet`).
        .sheet(item: Binding(get: { store.sheet }, set: { if $0 == nil { store.closeSheet() } })) { sheet in
            SheetRouter(stores: stores, sheet: sheet)
        }
        .disclosureGroupStyle(.row)
        // Help was asked for the first steps, which the sidebar has.
        .onChange(of: store.getStartedAsked) { side.open = true }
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
            if store.onFirstPage { FirstView(stores: stores) }
            else { StartView(store: store, start: stores.start, place: place) }
        case .inbox:
            InboxView(stores: stores)
        case .steward:
            StewardView(store: store, steward: stores.steward)
                // It works in no folder of its own: its commands run in the person's home folder.
                .environment(\.proseFolder, FileManager.default.homeDirectoryForCurrentUser)
                .environment(\.openURL, OpenURLAction { DocLinks.handle($0, store: store) })
        case .project(let id):
            if let p = store.project(id) { ProjectView(stores: stores, project: p).id(id) } else { GoneProjectView() }
        case .loops(let id):
            if let p = store.project(id) { LoopsView(store: store, loops: stores.loops, project: p).id(id) } else { GoneProjectView() }
        case .memory(let id):
            if let p = store.project(id) { MemoryView(store: store, memory: stores.memory, project: p).id(id) } else { GoneProjectView() }
        case .run, .solo:
            if let run = store.run { RecordPage(run: run, loops: stores.loops, memory: stores.memory) }
        case nil:
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}
