import AppKit
import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// Connecting accounts to the steward: the sheet that goes through a preset's steps, and what a
// connector's card shows once it is there. Every line, choice, check and count is the server's
// (`setup.presets`, the connection's view, the source's `connector`); the app only lays them out.

/// The sheet that connects an account, step by step as its preset lists them (`steps[].key`).
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_connect
package struct StewardConnectSheet: View {
    let store: AppStore
    let steward: StewardStore

    package init(store: AppStore, steward: StewardStore) {
        self.store = store
        self.steward = steward
    }

    package var body: some View {
        if let c = steward.stewardConnect {
            SheetLayout(title: c.flow?["title"].string ?? c.preset["title"].str, subtitle: c.preset["lead"].str, lead: {
                SourceMarkView(kind: "connector", preset: c.preset["preset"].str, size: 30)
            }, content: {
                VStack(alignment: .leading, spacing: 16) {
                    ConnectSteps(steps: c.steps.map { $0["label"].str }, at: c.step)
                    step(c)
                    if let p = c.error ?? c.flow.flatMap({ Problem($0["problem"]) }) {
                        ProblemNote(problem: p, store: store)
                    }
                }
            }, footer: {
                if c.step > 0 {
                    Button(L.text("上一步")) { steward.stewardConnect?.step -= 1 }.disabled(c.busy)
                }
                Spacer(minLength: 0)
                Button(L.text("取消")) { Task { await steward.connectCancel() } }.keyboardShortcut(.cancelAction)
                Button(primary(c)) { Task { await steward.connectNext() } }
                    .buttonStyle(.primary).keyboardShortcut(.defaultAction)
                    .disabled(c.busy || !c.ready)
            })
            .frame(width: 600, height: 620)
        }
    }

    @ViewBuilder private func step(_ c: StewardConnect) -> some View {
        switch c.key {
        case "about": ConnectAbout(say: c.preset["say"].array)
        case "password": ConnectAppPassword(steward: steward, c: c)
        case "allow": ConnectAllow(steward: steward, c: c)
        case "login", "check": ConnectLogin(steward: steward, c: c)
        case "want": ConnectWant(steward: steward, c: c)
        case "preview": ConnectPreview(c: c)
        case "address": ConnectAddress(steward: steward, c: c)
        case "tools": ConnectTools(steward: steward, c: c)
        default: ConnectUse(steward: steward, c: c)
        }
    }

    private func primary(_ c: StewardConnect) -> String {
        if c.busy { return L.text("正在连…") }
        guard c.step == c.steps.count - 1 else { return L.text("下一步") }
        if c.flow?["source"].string != nil { return L.text("保存") }
        return c.preset["preset"].str == "custom" ? L.text("添加") : L.text("开始收")
    }

}

/// Where the sheet is, as its steps' names with the current one marked.
private struct ConnectSteps: View {
    let steps: [String]
    let at: Int

    var body: some View {
        HStack(spacing: 6) {
            ForEach(Array(steps.enumerated()), id: \.offset) { i, s in
                if i > 0 { Image(systemName: "chevron.right").font(.caption2).foregroundStyle(.tertiary).accessibilityHidden(true) }
                Text(verbatim: "\(i + 1) \(s)").font(.caption.weight(i == at ? .semibold : .regular))
                    .foregroundStyle(i == at ? Color.primary : i < at ? Color.secondary : Color.secondary.opacity(0.6))
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L.text("第 \(at + 1) 步，共 \(steps.count) 步：\(steps.indices.contains(at) ? steps[at] : "")"))
    }
}

/// What a preset reads, where through, what goes to the model and what it never does.
private struct ConnectAbout: View {
    let say: [JSON]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(say, id: \.self) { row in
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(row["k"].str).font(.callout).foregroundStyle(row["no"].truthy ? Tone.red.color : .secondary).frame(width: 52, alignment: .leading)
                    Text(row["v"].str).font(.callout).fixedSize(horizontal: false, vertical: true)
                }
            }
            Text(L.text("点「下一步」就是同意按上面的方式读。随时可以在卡片上暂停或移除。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Gmail's address and an app password, made on Google's page for it; the main button checks them.
private struct ConnectAppPassword: View {
    let steward: StewardStore
    let c: StewardConnect
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L.text("Gmail 用「应用专用密码」登录：在 Google 账号里生成一个 16 位的密码，和邮箱一起填到这里。"))
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Button(L.text("在浏览器里打开 Google 的应用专用密码页")) {
                openURL(URL(string: "https://myaccount.google.com/apppasswords")!)
            }
            .buttonStyle(.link)
            Text(L.text("名字随便起，比如 Janus。打不开这一页，是因为还没开两步验证：先在 Google 账号的「安全性」里打开。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            FormField(L.text("邮箱")) {
                TextField("you@gmail.com", text: Binding(get: { c.address }, set: { steward.stewardConnect?.address = $0 }))
                    .textFieldStyle(.roundedBorder).disabled(c.signed)
            }
            FormField(L.text("应用专用密码"), hint: L.text("这个密码能登录你的邮箱，只存在这台 Mac 上，不进数据库和日志。Janus 只用它读，不发信、不改动，随时可以在 Google 那边删掉。")) {
                SecureField("xxxx xxxx xxxx xxxx", text: Binding(get: { c.password }, set: { steward.stewardConnect?.password = $0 }))
                    .textFieldStyle(.roundedBorder).disabled(c.signed)
            }
            SignedLine(c: c)
        }
    }
}

/// macOS's permission to read an app on this Mac: the button has the server ask macOS, which asks
/// the person in its own dialog; when macOS said no, where to change it.
private struct ConnectAllow: View {
    let steward: StewardStore
    let c: StewardConnect
    @Environment(\.openURL) private var openURL

    var body: some View {
        let allow = c.flow?["allow"] ?? .null
        VStack(alignment: .leading, spacing: 12) {
            Text(allow["lead"].str).font(.callout).fixedSize(horizontal: false, vertical: true)
            if let note = allow["note"].string {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if !c.signed {
                if c.busy {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text(allow["waiting"].str).font(.callout).foregroundStyle(.secondary)
                    }
                } else {
                    HStack(spacing: 8) {
                        Button(allow["line"].str) { Task { await steward.connectAllow() } }
                        if let url = URL(string: allow["settings"]["url"].str), !allow["settings"].isNull {
                            Button(allow["settings"]["line"].str) { openURL(url) }
                        }
                    }
                }
            }
            SignedLine(c: c)
        }
    }
}

/// Signing in in the browser (OAuth), or what checking a server of the person's own found, with a
/// token to give when it asks for one.
private struct ConnectLogin: View {
    let steward: StewardStore
    let c: StewardConnect

    var body: some View {
        let flow = c.flow ?? .null
        VStack(alignment: .leading, spacing: 12) {
            if !flow["checks"].array.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(flow["checks"].array, id: \.self) { check in
                        Label(check["line"].str, systemImage: check["ok"].truthy ? "checkmark.circle" : "exclamationmark.circle")
                            .font(.callout).foregroundStyle(check["ok"].truthy ? Color.primary : Tone.amber.color)
                    }
                }
            }
            if let through = flow["passesThrough"].string { Note(text: through, tone: .amber) }
            if !c.signed {
                switch flow["login"].str {
                case "oauth":
                    if flow["signed"].str == "waiting" {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text(L.text("等你在浏览器里完成…")).font(.callout).foregroundStyle(.secondary)
                        }
                    }
                    Button(flow["loginLine"].str) { Task { await steward.connectLogin() } }
                        .disabled(c.busy)
                case "token":
                    Text(L.text("没有 OAuth 的服务器在这里填令牌：header 名（默认 Authorization）和值，值只存在本机。"))
                        .font(.callout).fixedSize(horizontal: false, vertical: true)
                    HStack {
                        TextField("Authorization", text: Binding(get: { c.header }, set: { steward.stewardConnect?.header = $0 }))
                            .textFieldStyle(.roundedBorder).frame(width: 160)
                        SecureField(L.text("值"), text: Binding(get: { c.token }, set: { steward.stewardConnect?.token = $0 }))
                            .textFieldStyle(.roundedBorder)
                        Button(L.text("验证")) {
                            Task { await steward.connectSend(["token": JSON(c.token), "header": JSON(c.header)]) }
                        }
                        .disabled(c.token.isEmpty || c.busy)
                    }
                default:
                    if c.busy { ProgressView().controlSize(.small) }
                }
            }
            SignedLine(c: c)
        }
    }
}

/// 「已连上 …」 once it is.
private struct SignedLine: View {
    let c: StewardConnect

    var body: some View {
        if let line = c.flow?["signedLine"].string {
            Label(line, systemImage: "checkmark.circle.fill").font(.callout).foregroundStyle(Tone.green.color)
        }
    }
}

/// Its name, what the person wants collected from it in their own words, and (for a preset) the
/// tools it may look things up with while answering.
private struct ConnectWant: View {
    let steward: StewardStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            FormField(L.text("名字")) {
                TextField("", text: Binding(get: { c.name }, set: { steward.stewardConnect?.name = $0 })).textFieldStyle(.roundedBorder)
            }
            WantField(want: c.flow?["want"] ?? .null, text: Binding(get: { c.want }, set: { steward.stewardConnect?.want = $0 }))
            if !(c.flow?["tools"].array.isEmpty ?? true) {
                Divider()
                ConnectTools(steward: steward, c: c)
            }
        }
    }
}

/// What the person wants collected from an account, as the collecting agent reads it, with what
/// the text is for.
struct WantField: View {
    let want: JSON
    @Binding var text: String

    var body: some View {
        FormField(L.text("想收什么"), hint: want["note"].str) {
            TextArea(text: $text, placeholder: want["default"].str, minHeight: 90, label: L.text("想收什么"))
        }
    }
}

/// The server's tools: the read-only ones to turn on, the others named and locked.
private struct ConnectTools: View {
    let steward: StewardStore
    let c: StewardConnect

    var body: some View {
        let tools = c.flow?["tools"].array ?? []
        VStack(alignment: .leading, spacing: 6) {
            Text(L.text("回答时能查")).font(.callout.weight(.semibold))
            ForEach(tools, id: \.["name"].str) { t in
                Toggle(isOn: Binding(get: { c.tools.contains(t["name"].str) }, set: { on in
                    if on { steward.stewardConnect?.tools.insert(t["name"].str) } else { steward.stewardConnect?.tools.remove(t["name"].str) }
                })) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(verbatim: t["name"].str).font(.system(.callout, design: .monospaced))
                        Pill(t["readOnly"].truthy ? L.text("只读") : L.text("会改东西"), t["readOnly"].truthy ? .green : .red)
                        Text(t["description"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                .disabled(!t["readOnly"].truthy)
            }
            if let locked = c.flow?["lockedLine"].string {
                Text(locked).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// What collecting would bring in, as set: a few it would keep and skip, and what happens next.
private struct ConnectPreview: View {
    let c: StewardConnect

    var body: some View {
        if let p = c.preview {
            VStack(alignment: .leading, spacing: 12) {
                Text(p["line"].str).font(.headline)
                if !p["samples"].array.isEmpty {
                    Text(L.text("会收进的，举几条")).font(.callout.weight(.semibold))
                    ForEach(p["samples"].array, id: \.self) { s in
                        VStack(alignment: .leading, spacing: 1) {
                            Text(s["title"].str).font(.callout)
                            Text(s["meta"].str).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                if !p["skipped"].array.isEmpty {
                    Text(L.text("会跳过的，举几条")).font(.callout.weight(.semibold))
                    ForEach(p["skipped"].array, id: \.self) { k in
                        VStack(alignment: .leading, spacing: 1) {
                            Text(k["title"].str).font(.callout)
                            Text(k["reason"].str).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                Text(p["note"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        } else {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(L.text("正在看最近 7 天…")).font(.callout).foregroundStyle(.secondary)
            }
        }
    }
}

/// A server of the person's own: its address, or a config pasted from another app.
private struct ConnectAddress: View {
    let steward: StewardStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("", selection: Binding(get: { c.pasting }, set: { steward.stewardConnect?.pasting = $0 })) {
                Text(L.text("填地址")).tag(false)
                Text(L.text("粘贴配置")).tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().fixedSize()
            if c.pasting {
                FormField(L.text("Claude 的 .mcp.json、VS Code 的 servers，或单个服务器"), hint: L.text("只认 http 和 sse；在本机用命令启动的服务器暂时不支持。")) {
                    TextArea(text: Binding(get: { c.config }, set: { steward.stewardConnect?.config = $0 }),
                             placeholder: #"{ "mcpServers": { "kb": { "type": "http", "url": "https://…" } } }"#, minHeight: 140, mono: true)
                }
            } else {
                FormField(L.text("服务器地址"), hint: L.text("要 https 地址，只有本机地址可以用 http。")) {
                    TextField("https://example.com/mcp", text: Binding(get: { c.url }, set: { steward.stewardConnect?.url = $0 }))
                        .textFieldStyle(.roundedBorder)
                }
            }
        }
    }
}

/// Its name, and how it is used: only looked into while answering, or also collected from by the
/// collecting agent, as the person wants.
private struct ConnectUse: View {
    let steward: StewardStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            FormField(L.text("名字")) {
                TextField("", text: Binding(get: { c.name }, set: { steward.stewardConnect?.name = $0 })).textFieldStyle(.roundedBorder)
            }
            Picker("", selection: Binding(get: { c.collects }, set: { steward.stewardConnect?.collects = $0 })) {
                Text(L.text("只查不收：回答你时用勾上的工具查")).tag(false)
                Text(L.text("也收：收集的 Agent 定时用这些工具看一遍，收你想要的")).tag(true)
            }
            .pickerStyle(.radioGroup).labelsHidden()
            if c.collects {
                WantField(want: c.flow?["want"] ?? .null, text: Binding(get: { c.want }, set: { steward.stewardConnect?.want = $0 }))
            }
        }
    }
}

/// What a connector's card shows once opened: how it is used, what it collects, what the person wants of it and
/// how often it is collected, today's count and what the collecting agent left aside, the latest it collected, what goes to
/// the model, its tools, and its account.
struct ConnectorDetails: View {
    let steward: StewardStore
    let source: JSON
    @Environment(\.openURL) private var openURL

    var body: some View {
        let c = source["connector"]
        let id = source["id"].str
        VStack(alignment: .leading, spacing: 10) {
            if !c["use"].isNull {
                // A server of the person's own: only looked into, or collected from too, at a switch.
                row(L.text("怎么用")) {
                    Text(c["use"]["line"].str).font(.callout).fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 8)
                    Toggle(c["use"]["label"].str, isOn: Binding(get: { c["use"]["collect"].truthy }, set: { on in
                        Task { await steward.updateStewardSource(id, ["uses": JSON(on ? "collect" : "lookup")]) }
                    }))
                    .toggleStyle(.switch).controlSize(.small)
                }
            }
            if let collects = c["collects"].string {
                row(L.text("收什么")) {
                    Text(collects).font(.callout).fixedSize(horizontal: false, vertical: true)
                }
            }
            if !c["want"].isNull {
                ConnectorWant(steward: steward, id: id, want: c["want"])
            }
            if !c["every"].isNull {
                // How often the collecting agent reads it: the server's choices and words.
                let e = c["every"]
                row(e["label"].str) {
                    Picker(e["label"].str, selection: Binding(get: { e["every"].str }, set: { every in
                        Task { await steward.updateStewardSource(id, ["every": JSON(every)]) }
                    })) {
                        ForEach(e["choices"].array, id: \.["every"].str) { x in Text(x["label"].str).tag(x["every"].str) }
                    }
                    .labelsHidden().pickerStyle(.menu).fixedSize().controlSize(.small)
                    Text(e["note"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            if !c["today"].isNull {
                let open = steward.stewardPanels.skippedOpen.contains(id)
                let skipped = c["today"]["skipped"].array
                row(L.text("今天")) {
                    Text(c["today"]["line"].str).font(.callout)
                    Spacer(minLength: 8)
                    if !skipped.isEmpty {
                        Button(open ? L.text("收起跳过的") : L.text("看跳过的")) {
                            if open { steward.stewardPanels.skippedOpen.remove(id) } else { steward.stewardPanels.skippedOpen.insert(id) }
                        }
                        .buttonStyle(.link)
                    }
                }
                if open {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(c["today"]["skippedNote"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        ForEach(skipped, id: \.self) { k in
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(k["title"].str).font(.callout).lineLimit(1)
                                    Text(verbatim: [k["reason"].str, k["when"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer(minLength: 8)
                                Button(k["collectKind"].str) { Task { await steward.collectKind(id, key: k["key"].str) } }.buttonStyle(.link)
                            }
                        }
                    }
                    .padding(.leading, 84)
                }
            }
            if !c["recent"].array.isEmpty {
                row(L.text("最近收进")) {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(c["recent"].array, id: \.self) { r in
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text(r["title"].str).font(.callout).lineLimit(1)
                                Text(r["meta"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                Spacer(minLength: 8)
                                if let link = URL(string: r["link"].str), !r["link"].str.isEmpty {
                                    Button(L.text("原文 ↗")) { openURL(link) }.buttonStyle(.link)
                                }
                            }
                        }
                    }
                }
            }
            row(L.text("发给模型")) {
                Text(verbatim: [c["egress"].str, c["model"].str].filter { !$0.isEmpty }.joined(separator: " → "))
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if !c["tools"]["on"].array.isEmpty || c["tools"]["offLine"].string != nil {
                row(L.text("回答时能查")) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: c["tools"]["on"].strings.joined(separator: L.text("、"))).font(.system(.caption, design: .monospaced))
                        if let off = c["tools"]["offLine"].string { Text(off).font(.caption).foregroundStyle(.secondary) }
                    }
                    Spacer(minLength: 8)
                    if c["preset"].str == "custom" {
                        Button(L.text("选工具…")) { Task { await steward.connectAgain(source, at: "tools") } }.buttonStyle(.link)
                    }
                }
            }
            row(L.text("账号")) {
                Text(c["signed"].str).font(.callout).foregroundStyle(.secondary)
                Spacer(minLength: 8)
                if c["signedIn"].truthy, c["status"]["kind"].str != "login" {
                    if c["canSignOut"].truthy {
                    Button(L.text("退出登录")) {
                        guard confirm(L.text("退出「\(source["name"].str)」的登录？"),
                                      L.text("收进来的内容留着，重新登录后接着收。") + " " + source["connector"]["revoke"].str,
                                      ok: L.text("退出登录")) else { return }
                        Task { await steward.signOutConnector(source) }
                    }.buttonStyle(.link)
                    }
                } else {
                    Button(c["signInAgain"].str) { Task { await steward.connectAgain(source, at: "login") } }.buttonStyle(.link)
                }
            }
        }
    }

    private func row<Content: View>(_ label: String, @ViewBuilder _ content: () -> Content) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(label).font(.callout).foregroundStyle(.secondary).frame(width: 72, alignment: .leading)
            content()
        }
    }
}

/// The buttons a connector's status calls for, beside its line: sign in or allow again, try again,
/// see the new tools.
struct ConnectorStatusAction: View {
    let steward: StewardStore
    let source: JSON

    var body: some View {
        switch source["connector"]["status"]["kind"].str {
        case "login": Button(source["connector"]["signInAgain"].str) { Task { await steward.connectAgain(source, at: "login") } }
        case "down": Button(L.text("再试一次")) { Task { await steward.collectSteward() } }
            .disabled(steward.view?["look"]["busy"].truthy ?? false)
        case "newTools": Button(L.text("看看")) { Task { await steward.connectAgain(source, at: "tools") } }
        default: EmptyView()
        }
    }
}

/// What the person wants of a connected account, changed in place on its card; saved as a whole.
private struct ConnectorWant: View {
    let steward: StewardStore
    let id: String
    let want: JSON
    @Local private var text: String?

    var body: some View {
        let saved = want["text"].str
        VStack(alignment: .leading, spacing: 6) {
            WantField(want: want, text: Binding(get: { text ?? saved }, set: { text = $0 }))
            if let t = text, t != saved {
                HStack {
                    Spacer()
                    Button(L.text("还原")) { text = nil }
                    Button(L.text("保存")) {
                        Task {
                            await steward.setConnectorWant(id, t)
                            text = nil
                        }
                    }
                    .buttonStyle(.primary)
                    .disabled(t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }
}
