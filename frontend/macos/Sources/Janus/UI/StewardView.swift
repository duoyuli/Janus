import SwiftUI

/// The steward's page: setting it up (the model, then consent to send what the sources
/// hold to it), then its pages, a segment each in the window's toolbar: the conversation, laid out
/// as a chat is, with what waits for approval and the follow-ups at its head; the briefs; its
/// context: the sources, the wiki it writes, and what it did; and how it works with the teams. What belongs
/// to a page is set on it; its name, model, WeChat and privacy are Settings › 管家. Everything shown is the server's
/// view (`GET /api/steward`); the page only lays it out and sends what the person does.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward
struct StewardView: View {
    let store: AppStore

    var body: some View {
        let a = store.steward ?? .null
        let step = a["setup"]["step"].string
        let ready = store.steward != nil && step != "model" && step != "consent"
        Group {
            if store.steward == nil {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if !ready {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        PageHeader(title: store.stewardName, subtitle: L.text("读你这台电脑上的信息，每天写简报、找出要跟进的事、写你的个人 Wiki"))
                        StewardSetup(store: store, view: a)
                    }
                    .padding(24).frame(maxWidth: 860, alignment: .leading).frame(maxWidth: .infinity)
                }
            } else if store.stewardPage == .conversation {
                // The frame of a chat: who it is above, the conversation as a card under it.
                VStack(alignment: .leading, spacing: 14) {
                    StewardIdentity(store: store, view: a)
                    StewardConversation(store: store, view: a).frame(maxHeight: .infinity)
                }
                .padding(20)
                .frame(maxWidth: 980, maxHeight: .infinity, alignment: .topLeading)
                .frame(maxWidth: .infinity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) { page(a) }
                        .padding(24).frame(maxWidth: 980, alignment: .leading).frame(maxWidth: .infinity)
                }
            }
        }
        .sheet(isPresented: Binding(get: { store.stewardGoalDraft != nil }, set: { if !$0 { store.stewardGoalDraft = nil } })) {
            if let d = a["teams"]["drafts"].array.first(where: { $0["id"].str == store.stewardGoalDraft }) {
                StewardDraftSheet(store: store, draft: d) { store.stewardGoalDraft = nil }
            } else {
                // Sent, let go or lapsed meanwhile.
                VStack(spacing: 12) {
                    Text(L.text("这个草稿已经处理过了")).foregroundStyle(.secondary)
                    Button(L.text("关闭")) { store.stewardGoalDraft = nil }
                }
                .padding(24).frame(width: 360)
            }
        }
        .sheet(isPresented: Binding(get: { store.stewardPlan != nil }, set: { if !$0 { store.stewardPlan = nil } })) {
            if let p = a["today"]["tidyPlans"].array.first(where: { $0["id"].str == store.stewardPlan }) {
                StewardPlanSheet(store: store, plan: p) { store.stewardPlan = nil }
            } else {
                // Run, set aside or replaced meanwhile.
                VStack(spacing: 12) {
                    Text(L.text("这份收拾方案已经处理过了")).foregroundStyle(.secondary)
                    Button(L.text("关闭")) { store.stewardPlan = nil }
                }
                .padding(24).frame(width: 360)
            }
        }
        .sheet(isPresented: Binding(get: { store.stewardSend != nil }, set: { if !$0 { store.stewardSend = nil } })) {
            StewardFollowUpSendSheet(store: store)
        }
        .sheet(isPresented: Binding(get: { store.stewardConnect != nil }, set: { if !$0 { Task { await store.connectCancel() } } })) {
            StewardConnectSheet(store: store)
        }
        .navigationTitle(store.stewardName)
        .toolbar {
            if ready {
                ToolbarItem(placement: .principal) {
                    Picker(L.text("管家的页面"), selection: Binding(get: { store.stewardPage }, set: { store.stewardPage = $0 })) {
                        ForEach(StewardPage.allCases) { p in Text(p.title).tag(p) }
                    }
                    .pickerStyle(.segmented)
                    .fixedSize()
                }
            }
        }
        .task { await store.loadSteward() }
    }

    @ViewBuilder private func page(_ a: JSON) -> some View {
        switch store.stewardPage {
        case .briefs: StewardBriefs(store: store, view: a)
        case .backstage: StewardBackstagePage(store: store, view: a)
        case .teams: StewardTeamsPage(store: store, teams: a["teams"])
        case .conversation: EmptyView()
        }
    }
}

/// The steward's picture, wherever it is shown as a speaker: the sidebar's symbol, filled.
struct StewardAvatar: View {
    let size: CGFloat

    var body: some View {
        Image(systemName: "person.crop.circle.fill")
            .resizable().scaledToFit()
            .foregroundStyle(Color.accent)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Above the conversation, as above a chat: the steward, its model and what it watches (the
/// server's `glance`); WeChat's state on the right once it was connected, a way to Settings › 管家 › 微信.
struct StewardIdentity: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let w = view["wechat"]
        let linked = WechatState.of(w).linked
        HStack(alignment: .center, spacing: 12) {
            StewardAvatar(size: 34)
            VStack(alignment: .leading, spacing: 2) {
                Text(store.stewardName).font(.display(.title3))
                Text(verbatim: [view["setup"]["model"].str, view["glance"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer()
            if linked {
                Button { store.openSettings(.wechat) } label: {
                    HStack(spacing: 5) {
                        Circle().fill(w.tone().color).frame(width: 7, height: 7)
                        Text(L.text("微信 · \(w["title"].str)"))
                    }
                }
                .buttonStyle(.borderless)
                .help(L.text("微信的连接，在设置 › 管家里"))
            }
        }
    }
}

/// The conversation, as a chat's card: its head, then what waits for approval and the follow-ups
/// (`StewardStrip`), the person's messages and the replies by day, each reply with what it kept
/// (to take back right there), and the field to write in at the foot with the settings that shape
/// the replies beside the send button. A reply takes as long as the steward's run; the field stays
/// open meanwhile, and what is sent then goes into that run.
struct StewardConversation: View {
    let store: AppStore
    let view: JSON
    /// The messages sent here still waiting for their answer.
    @Local private var waiting = 0

    var body: some View {
        let messages = view["messages"].array
        Card(padding: 0, spacing: 0) {
            HStack(spacing: 8) {
                Text(L.text("对话")).font(.headline)
                Spacer()
                if view["working"].string != nil { Pill(L.text("在干活"), .blue) }
            }
            .padding(12)
            Divider()
            StewardStrip(store: store, view: view)
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 16) {
                        if view["sources"].array.isEmpty {
                            EmptyState(title: L.text("还没有信息源"), detail: L.text("加一个文件夹、Agent 会话或系统通知，管家才有东西可读。"), tint: .accent) {
                                Button(L.text("去加信息源")) { store.showStewardBackstage(.sources) }.buttonStyle(.primary)
                            }
                        }
                        if messages.isEmpty {
                            Text(L.text("跟它说说你的事，让它记下；或者让它归纳，比如「这周我答应过谁什么事？」"))
                                .foregroundStyle(.secondary).padding(.top, 8)
                        }
                        ForEach(Array(messages.enumerated()), id: \.element["id"].str) { i, m in
                            if i == 0 || messages[i - 1]["day"] != m["day"] {
                                Text(m["day"].str).font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity)
                            }
                            StewardMessage(store: store, message: m)
                        }
                        if let w = view["working"].string {
                            HStack(spacing: 8) { ProgressView().controlSize(.small); Text(w).font(.callout).foregroundStyle(.secondary) }
                        } else if let f = Problem(view["failure"]) {
                            ProblemNote(problem: f, store: store)
                        }
                        Color.clear.frame(height: 1).id("end")
                    }
                    .padding(.horizontal, 16).padding(.vertical, 14)
                }
                .frame(maxHeight: .infinity)
                .onAppear { proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: messages.count) { withAnimation { proxy.scrollTo("end", anchor: .bottom) } }
            }
            Divider()
            composer
        }
    }

    /// The field, then a row as under a chat's: where what is said is kept, then clearing the
    /// conversation beside the send button.
    private var composer: some View {
        let talkable = view["talkable"].truthy
        return VStack(alignment: .leading, spacing: 10) {
            Composer(text: Binding(get: { store.stewardDraft }, set: { store.stewardDraft = $0 }),
                     images: Binding(get: { store.stewardImages }, set: { store.stewardImages = $0 }),
                     placeholder: L.text("发消息给 \(store.stewardName) · ⌘V 贴截图 · \(SendKeySetting.shared.value.symbol) 发送"),
                     disabled: !talkable, minHeight: 44) { send() }
            HStack(spacing: 14) {
                Text(L.text("你说的它会记进 Wiki，在「上下文」的「Wiki」里随时能改")).foregroundStyle(.secondary).lineLimit(1)
                Spacer(minLength: 8)
                Button(L.text("清空对话…")) { clear() }
                    .disabled(waiting > 0 || view["messages"].array.isEmpty)
                Button(L.text("发送")) { send() }.buttonStyle(.primary).disabled(!drafting || !talkable)
            }
            .font(.caption)
        }
        .padding(12)
    }

    private var drafting: Bool {
        !store.stewardDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !store.stewardImages.isEmpty
    }

    private func clear() {
        if confirm(L.text("清空和管家的对话？"), L.text("对话里的消息都删掉，之后问它时不再带上；它已经写下的 Wiki、跟进和简报都留着。"), ok: L.text("清空")) {
            Task { await store.clearStewardMessages() }
        }
    }

    private func send() {
        let text = store.stewardDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let images = store.stewardImages
        guard !text.isEmpty || !images.isEmpty else { return }
        waiting += 1
        store.stewardDraft = ""
        store.stewardImages = []
        Task {
            // Not answered: what was written comes back to the field, unless something new is there.
            if !(await store.askSteward(text, images: images)) && store.stewardDraft.isEmpty && store.stewardImages.isEmpty {
                store.stewardDraft = text
                store.stewardImages = images
            }
            waiting -= 1
        }
    }
}

/// At the head of the conversation, as a chat's plan sits at the head of its card: each goal the
/// steward drafted for a team, each folder tidying plan waiting for the person, and the follow-ups on one line that opens into the list (send to a
/// team, tick, delete). Nothing when neither has anything.
struct StewardStrip: View {
    let store: AppStore
    let view: JSON
    @Local private var open = true

    var body: some View {
        let t = view["today"]
        let drafts = view["teams"]["drafts"].array
        let plans = t["tidyPlans"].array
        let followUps = t["followUps"].array
        if !drafts.isEmpty || !plans.isEmpty || !followUps.isEmpty {
            // As tall as it is while the card has room, scrolling in place when not: a long list of
            // follow-ups never pushes the conversation and its field out of the window.
            Yielding {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(drafts.enumerated()), id: \.element["id"].str) { i, d in
                        if i > 0 { Divider().padding(.leading, 12) }
                        StewardDraftLine(store: store, draft: d)
                    }
                    ForEach(Array(plans.enumerated()), id: \.element["id"].str) { i, p in
                        if i > 0 || !drafts.isEmpty { Divider().padding(.leading, 12) }
                        StewardPlanLine(store: store, plan: p)
                    }
                    if !followUps.isEmpty {
                        if !drafts.isEmpty || !plans.isEmpty { Divider().padding(.leading, 12) }
                        followUpLine(followUps)
                        if open {
                            VStack(alignment: .leading, spacing: 8) {
                                ForEach(followUps, id: \.["id"].str) { f in
                                    StewardFollowUpRow(store: store, row: f, sendTo: t["sendTo"].array, manage: true)
                                }
                            }
                            .padding(.leading, 30).padding(.trailing, 12).padding(.bottom, 10)
                        }
                    }
                }
                .font(.callout)
            }
            Divider()
        }
    }

    /// The follow-ups folded into one line: how many are left, and, folded, what they are.
    private func followUpLine(_ followUps: [JSON]) -> some View {
        let left = followUps.filter { !$0["done"].truthy }
        return Button { withAnimation(Motion.quick) { open.toggle() } } label: {
            HStack(spacing: 8) {
                Text(L.text("跟进")).fontWeight(.semibold)
                Text(verbatim: "\(left.count)").monospacedDigit().foregroundStyle(.secondary)
                if !open {
                    Text(verbatim: left.map { $0["text"].str }.joined(separator: " · ")).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                    .rotationEffect(.degrees(open ? 90 : 0))
            }
            .padding(.horizontal, 12).padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(open ? L.text("收起跟进") : L.text("展开跟进"))
        .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
    }
}

/// One message, as on a chat: the person's in a bubble on the right; a reply under the
/// steward's name, across the conversation, with what it kept under it; what a team's run asked
/// or delivered as a card with its parts; the day's brief and a follow-up whose time came as a
/// line Janus wrote.
struct StewardMessage: View {
    let store: AppStore
    let message: JSON

    var body: some View {
        if message["kind"].str == "summary" {
            StewardSummaryRow(message: message)
        } else if message["kind"].str == "team", !message["parts"].isNull {
            HStack {
                StewardTeamCard(store: store, message: message).help(message["at"].str)
                Spacer(minLength: 80)
            }
        } else if ["brief", "due"].contains(message["kind"].str) {
            StewardNoticeLine(store: store, message: message)
        } else if message["kind"].str == "user" {
            mine
        } else {
            reply
        }
    }

    @ViewBuilder private var images: some View {
        let images = message["images"].array
        if !images.isEmpty { StewardImages(store: store, images: images) }
    }

    private var mine: some View {
        HStack {
            Spacer(minLength: 60)
            VStack(alignment: .trailing, spacing: 4) {
                images
                if !message["text"].str.isEmpty { Text(message["text"].str).textSelection(.enabled) }
                StewardMessageVia(message: message)
            }
            .padding(10)
            .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.card))
            .help(message["at"].str)
        }
    }

    private var reply: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                StewardAvatar(size: 18)
                Text(verbatim: store.stewardName).font(.caption).foregroundStyle(.secondary)
            }
            images
            if !message["text"].str.isEmpty { MarkdownText(text: message["text"].str) }
            let kept = message["kept"].array
            if !kept.isEmpty {
                FlowLayout(spacing: 6) {
                    ForEach(kept, id: \.["id"].str) { k in
                        HStack(spacing: 6) {
                            Text(verbatim: "\(k["label"].str) · ").foregroundStyle(.secondary)
                                + Text(k["text"].str).foregroundStyle(k["undone"].truthy ? .secondary : .primary)
                            if k["undone"].truthy {
                                Text(L.text("已撤销")).foregroundStyle(.secondary)
                            } else if k["canUndo"].truthy {
                                Button(L.text("撤销")) { Task { await store.undoSteward(k["id"].str) } }.buttonStyle(.link)
                            }
                        }
                        .font(.caption)
                        .strikethrough(k["undone"].truthy)
                        .padding(.horizontal, 8).padding(.vertical, 3)
                        .overlay(Capsule().strokeBorder(Color.line))
                        // The whole command where the chip shows part of it; else when it was said.
                        .help(k["detail"].str.isEmpty ? message["at"].str : k["detail"].str)
                    }
                }
            }
            // Where it looked while answering: 「查了 GitHub 2 次」.
            let looked = message["looked"].array
            if !looked.isEmpty {
                FlowLayout(spacing: 6) {
                    ForEach(looked, id: \.self) { x in
                        HStack(spacing: 4) {
                            SourceMarkView(kind: "connector", preset: x["preset"].str, size: 14)
                            Text(x["line"].str)
                        }
                        .font(.caption).foregroundStyle(.secondary)
                        .padding(.horizontal, 8).padding(.vertical, 3)
                        .background(Color.secondary.opacity(0.08), in: Capsule())
                    }
                }
            }
            StewardMessageVia(message: message)
        }
        .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
        .help(message["at"].str)
    }
}

/// Where the conversation was folded into a summary: one quiet line across it, opening into what
/// the service wrote about it (`detail`) and the summary itself.
struct StewardSummaryRow: View {
    let message: JSON
    @Local private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button { withAnimation(Motion.quick) { open.toggle() } } label: {
                HStack(spacing: 8) {
                    VStack { Divider() }
                    Image(systemName: "text.append").accessibilityHidden(true)
                    Text(message["line"].str)
                    Image(systemName: "chevron.right").rotationEffect(.degrees(open ? 90 : 0)).accessibilityHidden(true)
                    VStack { Divider() }
                }
                .font(.caption).foregroundStyle(.secondary)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(open ? L.text("收起摘要") : L.text("展开摘要"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                VStack(alignment: .leading, spacing: 8) {
                    Text(message["detail"].str).font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    MarkdownText(text: message["text"].str)
                }
                .padding(12)
                .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
                .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: Radius.control))
            }
        }
    }
}

/// The pictures sent with a message, small, read from the service (`images[].url`); a click
/// shows one large.
struct StewardImages: View {
    let store: AppStore
    let images: [JSON]

    var body: some View {
        HStack(spacing: 6) {
            ForEach(Array(images.enumerated()), id: \.offset) { i, img in
                ServedImage(api: store.api, url: img["url"].str, size: 96, label: L.text("第 \(i + 1) 张图片"), click: .enlarge)
            }
        }
    }
}

/// The first two steps: the model, then consent. The third (sources) is the sources page.
struct StewardSetup: View {
    let store: AppStore
    let view: JSON
    /// Back at the model from the consent step.
    @Local private var editModel = false

    var body: some View {
        let step = view["setup"]["step"].str
        let steps = view["setup"]["steps"].array.map { ($0["id"].str, $0["label"].str) }
        let at = steps.firstIndex { $0.0 == step } ?? 0
        HStack(spacing: 14) {
            ForEach(Array(steps.enumerated()), id: \.offset) { i, s in
                HStack(spacing: 5) {
                    Text(i < at ? "✓" : "\(i + 1)")
                        .font(.caption.weight(.bold))
                        .frame(width: 18, height: 18)
                        .background((i < at ? Tone.green.color : i == at ? Color.accent : Color.secondary).opacity(0.18), in: Circle())
                    Text(s.1).foregroundStyle(i == at ? .primary : .secondary)
                }
            }
        }
        if step == "model" || editModel {
            Card {
                Text(L.text("先选一个模型")).font(.headline)
                Text(view["setup"]["apisNote"].str)
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                StewardModelForm(store: store, setup: view["setup"]) { editModel = false }
            }
        } else {
            StewardConsent(store: store, setup: view["setup"]) { editModel = true }
        }
    }
}

/// The model the steward uses: the kind of endpoint, its address, the model and the key. The
/// key is never shown again once saved; an empty field keeps it.
struct StewardModelForm: View {
    let store: AppStore
    let setup: JSON
    /// After the server has the settings saved.
    var saved: () -> Void = {}
    @Local private var api = "openai"
    @Local private var baseUrl = ""
    @Local private var model = ""
    @Local private var key = ""
    @Local private var saving = false

    /// The format picked, as the server words it.
    private var chosen: JSON { setup["apis"].array.first { $0["api"].str == api } ?? .null }

    private var dirty: Bool {
        api != setup["api"].str || baseUrl != setup["baseUrl"].str || model != setup["model"].str || !key.isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingRow(title: L.text("接口类型"), font: .body) {
                Picker(L.text("接口类型"), selection: $api) {
                    ForEach(setup["apis"].array, id: \.self) { a in Text(a["label"].str).tag(a["api"].str) }
                }
                .labelsHidden().fixedSize()
            }
            SettingRow(title: L.text("接口地址"), detail: chosen["detail"].str, font: .body) {
                TextField(chosen["urlHint"].str, text: $baseUrl)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("模型"), font: .body) {
                TextField(chosen["modelHint"].str, text: $model)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("密钥"), detail: L.text("存在本机，只在管家干活时交给它"), font: .body) {
                SecureField(setup["keySet"].truthy ? L.text("已保存，留空不改") : L.text("API 密钥"), text: $key)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            HStack {
                Spacer()
                if setup["consented"].string != nil && setup["keySet"].truthy && !setup["model"].str.isEmpty {
                    if let testing = store.stewardTesting {
                        // A running count, so the person sees how fast the model answers.
                        TimelineView(.periodic(from: testing, by: 0.1)) { ctx in
                            Text(L.text("正在试连… \(String(format: "%.1f", ctx.date.timeIntervalSince(testing))) 秒"))
                                .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                        }
                    } else if let tried = store.stewardTest {
                        Text(tried["text"].str).font(.callout).foregroundStyle(tried["ok"].truthy ? Tone.green.color : Tone.red.color)
                            .lineLimit(2).textSelection(.enabled)
                    }
                    Button(L.text("试连")) { Task { await store.testSteward() } }
                        .disabled(dirty || store.stewardTesting != nil)
                        .help(L.text("让模型回一句话，看设置对不对、有多快"))
                }
                Button(L.text("保存")) {
                    saving = true
                    Task {
                        var body: JSON = ["api": JSON(api), "baseUrl": JSON(baseUrl), "model": JSON(model)]
                        if !key.isEmpty { body["key"] = JSON(key) }
                        if await store.saveStewardSettings(body) { key = "" }
                        saving = false
                    }
                }
                .buttonStyle(.primary)
                .disabled(saving || !dirty || model.trimmingCharacters(in: .whitespaces).isEmpty || (!setup["keySet"].truthy && key.isEmpty))
            }
        }
        .onAppear(perform: reset)
        .onChange(of: setup) { reset(); saved() }
    }

    private func reset() {
        api = setup["api"].str.isEmpty ? "openai" : setup["api"].str
        baseUrl = setup["baseUrl"].str
        model = setup["model"].str
    }
}

/// The second step: what reading the sources means, and the person's choice.
struct StewardConsent: View {
    let store: AppStore
    let setup: JSON
    let editModel: () -> Void

    var body: some View {
        Card(tint: Tone.amber.color) {
            Text(L.text("管家会读到很多隐私")).font(.headline)
            VStack(alignment: .leading, spacing: 6) {
                ForEach([
                    L.text("你给它的信息源（文件夹、和编码 Agent 的对话、系统通知）里有大量私人内容。"),
                    L.text("它干活时会把读到的内容发给你配置的模型接口：\(setup["baseUrl"].str.isEmpty ? L.text("默认地址") : setup["baseUrl"].str)。"),
                    L.text("收进来的内容存在本机的 Janus 数据库里，不加密；随时可以在「设置」里全部删掉。"),
                    L.text("它只会读、记、提收拾方案：改你的文件夹要你逐项批准，没有发消息、删除、付款的能力。"),
                ], id: \.self) { line in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(verbatim: "·").foregroundStyle(.secondary)
                        Text(line).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .font(.callout)
            Text(L.text("想更私密，就用本机的模型服务（一般是 OpenAI Chat Completions 格式的地址）。"))
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button(L.text("改模型设置")) { editModel() }
                    .help(L.text("回到上一步"))
                Spacer()
                Button(L.text("我知道了，同意")) { Task { await store.stewardConsent(true) } }
                    .buttonStyle(.primary)
            }
        }
    }
}

/// A line Janus wrote into the conversation without the model: the day's brief, which opens on its
/// own page, or a follow-up whose time came. The words are the server's.
struct StewardNoticeLine: View {
    let store: AppStore
    let message: JSON

    var body: some View {
        let due = message["kind"].str == "due"
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: due ? "alarm" : "doc.text").foregroundStyle(due ? Tone.amber.color : Color.secondary)
            Text(message["text"].str).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            if let open = message["parts"]["open"].string {
                Button(open) {
                    Task {
                        store.stewardPage = .briefs
                        await store.showStewardBrief(message["parts"]["brief"].str)
                    }
                }
                .buttonStyle(.link).font(.callout)
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 2)
        .help(message["at"].str)
    }
}
