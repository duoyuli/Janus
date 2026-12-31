import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The steward's page: the conversation with it, and beside it a panel with what came of that (the
/// day, follow-ups, briefs, wiki) and where it comes from (sources, what it did). In a narrow window
/// the panel lies over the conversation. Until it has a model and the person's consent, the start
/// page is there instead. Everything shown is the server's view (`GET /api/steward`); the page only
/// lays it out and sends what the person does.
package struct StewardView: View {
    let store: AppStore
    let steward: StewardStore

    package init(store: AppStore, steward: StewardStore) {
        self.store = store
        self.steward = steward
    }

    package var body: some View {
        VStack(spacing: 6) {
            bar
            if steward.view == nil {
                loading.frame(maxWidth: .infinity, maxHeight: .infinity).pane()
            } else {
                loading
            }
        }
        .task { await steward.loadSteward() }
    }

    private var loading: some View {
        LoadableView(state: steward.read, store: store, retry: { await steward.loadSteward() }) { a in
            if StewardSetupStage.of(a)?.holdsPages == true {
                StewardStart(store: store, steward: steward, setup: a["setup"])
            } else {
                StewardDesk(store: store, steward: steward, view: a)
            }
        }
    }

    private var bar: some View {
        Bar {
            StewardFace(size: 20)
            Text(verbatim: steward.stewardName).font(.strong).padding(.leading, 2)
        } trail: {
            if let a = steward.view, StewardSetupStage.of(a)?.holdsPages != true {
                let wechat = a["wechat"]
                Button { store.openSettings(.wechat) } label: {
                    Text(WechatState.of(wechat).linked ? L.text("微信 · \(wechat["title"].str)") : L.text("连接微信"))
                }
                .buttonStyle(.option)
                .foregroundStyle(WechatState.of(wechat) == .lapsed ? Color.you : .dim)
                IconButton(symbol: "sidebar.right", label: store.stewardTab == nil ? L.text("打开今天、跟进、简报和 Wiki") : L.text("关上右边一栏"),
                           color: store.stewardTab == nil ? .dim : .ink) {
                    store.stewardTab = store.stewardTab == nil ? .today : nil
                }
                IconButton(symbol: "gearshape", label: L.text("管家的设置"), color: .dim) { store.openSettings(.steward) }
            }
        }
    }
}

/// The conversation and the panel, side by side where both have room.
private struct StewardDesk: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    /// How wide the panel's bar is with every tab in it, measured: longer in English.
    @Local private var bar: CGFloat = 0

    var body: some View {
        GeometryReader { page in
            let narrow = PanelRoom.narrow(page.size.width), full = store.stewardPanelFull
            PanelBeside(width: page.size.width, open: store.stewardTab != nil, full: full, fits: bar) {
                StewardConversation(store: store, steward: steward, view: view).pane()
            } panel: {
                if let tab = store.stewardTab { StewardPanel(store: store, steward: steward, view: view, tab: tab, over: narrow) { bar = $0 }.pane() }
            }
            .onEsc(perform: store.tourStage != nil ? nil : steward.stewardPanels.picking != nil ? { steward.stewardPanels.picking = nil } : full ? { store.stewardPanelFull = false } : narrow && store.stewardTab != nil ? { store.stewardTab = nil } : nil)
            .onChange(of: steward.stewardPanels.draftSought) { _, draft in
                if draft != nil { stepAside(narrow) }
            }
            .onChange(of: steward.stewardPanels.writes) { stepAside(narrow) }
            .onAppear { store.placeSteward(narrow: narrow) }
            .pickAllKey(steward.stewardPanels.picking != nil) { steward.pickAllFollowUps() }
            .undoesFollowUps(steward)
        }
    }

    /// What is looked at next is in the conversation: a panel over it steps aside.
    private func stepAside(_ narrow: Bool) {
        store.stewardPanelFull = false
        if narrow { store.stewardTab = nil }
    }
}

/// The names of the panel's tabs, every one of them in sight: those that do not fit beside the
/// conversation, as longer words may not, go on a second row.
struct StewardTabs: View {
    let tab: StewardTab
    let show: (StewardTab) -> Void
    /// Told how wide they are on one row.
    let needs: (CGFloat) -> Void

    var body: some View {
        FlowLayout(spacing: 2) { ForEach(StewardTab.allCases) { label($0) } }
            .background {
                HStack(spacing: 2) { ForEach(StewardTab.allCases) { word($0) } }
                    .fixedSize().hidden()
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { needs($0.rounded(.up)) }
            }
    }

    private func label(_ t: StewardTab) -> some View {
        Button { show(t) } label: {
            word(t)
                .foregroundStyle(t == tab ? Color.ink : .dim)
                .background(t == tab ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .fixedSize()
        .accessibilityAddTraits(t == tab ? .isSelected : [])
    }

    private func word(_ t: StewardTab) -> some View {
        Text(t.title).padding(.horizontal, 7).frame(minHeight: 28)
    }
}

/// The panel: its tabs, a way to give it the page or close it, and the tab shown.
private struct StewardPanel: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    let tab: StewardTab
    /// It lies over the conversation.
    let over: Bool
    /// Told how wide the bar is with every tab in it.
    let needs: (CGFloat) -> Void

    /// What the bar holds besides the tabs: its two buttons, the gaps and the room at its ends.
    private static let rest = IconSize.small.rawValue + IconSize.regular.rawValue + 2 * (11 + 2 + 8)

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 2) {
                StewardTabs(tab: tab) { store.stewardTab = $0 } needs: { needs($0 + Self.rest) }
                PanelFullButton(full: Bindable(store).stewardPanelFull)
                IconButton(symbol: "xmark", label: L.text("关上右边一栏"), size: .regular, color: .dim) { store.stewardTab = nil }
            }
            .padding(.horizontal, 8).padding(.vertical, 6)
            Color.line.frame(height: 1)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { page }
                    .frame(maxWidth: PanelRoom.text, alignment: .leading)
                    .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 24)
                    .frame(maxWidth: .infinity)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if tab == .followUps, let picks = steward.stewardPanels.picking { PickBar(steward: steward, picks: picks) }
            }
            // Each tab starts at its own top.
            .id(tab)
        }
    }

    @ViewBuilder private var page: some View {
        switch tab {
        case .today: StewardToday(store: store, steward: steward, view: view)
        case .followUps: StewardFollowUps(store: store, steward: steward, followUps: view["followUps"])
        case .briefs: StewardBriefs(store: store, steward: steward, view: view, over: over)
        case .wiki: StewardWiki(store: store, steward: steward, view: view)
        case .sources: StewardSources(store: store, steward: steward, view: view)
        case .activity: StewardActivity(steward: steward, days: view["activity"].array)
        }
    }
}

/// Before the steward can work: what it is for, then the two things it needs, a model of the
/// person's own and their consent to read, which says what goes where. The model itself is filled in
/// where it is changed later, Settings › 管家. The consent is to what these lines say: a change to
/// what the steward reads, sends, keeps or deletes changes them too.
private struct StewardStart: View {
    let store: AppStore
    let steward: StewardStore
    let setup: JSON
    @Local private var agreeing = false

    var body: some View {
        let ready = StewardSetupStage(rawValue: setup["step"].str) == .consent
        GeometryReader { page in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text(L.text("让管家替你留意")).font(.display).padding(.bottom, 14)
                    line(L.text("它看你打开的信息源，记下要跟进的事，写每天的简报，也能替你把活派到项目里。"))
                    step(L.text("先给它一个模型")) {
                        line(ready ? L.text("\(setup["model"].str)，已填好密钥。") : L.text("要一个接口地址、模型名和密钥。它不用你的 Claude 或 Codex 账号。"))
                        Button(ready ? L.text("修改") : L.text("去填")) { store.openSettings(.steward) }
                            .buttonStyle(ready ? FilledButtonStyle.line : .primary)
                    }
                    .padding(.top, 22)
                    step(L.text("再同意它读取")) {
                        line(L.text("信息源里有大量私人内容。它干活时，读到的会发给你填的那个接口\(setup["baseUrl"].str.isEmpty ? "" : L.text("（\(setup["baseUrl"].str)）"))；想更私密，就用这台 Mac 上的模型服务。"))
                        line(setup["actsNote"].str)
                        line(L.text("收进来的内容只存在这台 Mac 上，不加密，随时能全部删掉。收拾你的文件夹要你先点头。"))
                        line(L.text("同意之前，它不收集也不干活；读哪些地方，之后一个个打开。"))
                        Button(L.text("同意，开始")) { $agreeing.run { await steward.stewardConsent(true) } }
                            .buttonStyle(.primary).disabled(!ready || agreeing)
                    }
                    .padding(.top, 14)
                }
                .frame(maxWidth: 740, alignment: .leading)
                .padding(.horizontal, 20).padding(.bottom, 30)
                .padding(.top, min(max(20, page.size.height * 0.09), 110))
                .frame(maxWidth: .infinity)
            }
        }
        .background(DotGrid())
        .pane()
    }

    private func line(_ text: String) -> some View {
        Text(text).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
    }

    private func step<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.strong).accessibilityAddTraits(.isHeader)
            content()
        }
        .padding(.horizontal, 18).padding(.vertical, 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
    }
}
