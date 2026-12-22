import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// Connecting accounts to the steward: the sheet that goes through a preset's steps, and what a
// connected account shows once it is there. Every line, choice, check and count is the server's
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
                SourceMark(kind: "connector", preset: c.preset["preset"].str, size: 24)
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
                if i > 0 { Image(systemName: "chevron.right").font(.system(size: 9)).foregroundStyle(Color.faint).accessibilityHidden(true) }
                Text(verbatim: "\(i + 1) \(s)").foregroundStyle(i == at ? Color.ink : .faint)
            }
        }
        .font(.note)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L.text("第 \(at + 1) 步，共 \(steps.count) 步：\(steps.indices.contains(at) ? steps[at] : "")"))
    }
}

/// What a preset reads, where through, what goes to the model and what it never does.
private struct ConnectAbout: View {
    let say: [JSON]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Labelled(rows: say.map { ($0["k"].str, $0["v"].str) })
            Text(L.text("点「下一步」就是同意按上面的方式读，随时可以关掉或移除。")).foregroundStyle(Color.faint)
                .fixedSize(horizontal: false, vertical: true)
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
                .fixedSize(horizontal: false, vertical: true)
            Button(L.text("在浏览器里打开 Google 的应用专用密码页")) {
                openURL(URL(string: "https://myaccount.google.com/apppasswords")!)
            }
            .buttonStyle(.line)
            Text(L.text("名字随便起，比如 Janus。打不开这一页，是因为还没开两步验证：先在 Google 账号的「安全性」里打开。"))
                .font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            FormField(L.text("邮箱")) {
                TextField("you@gmail.com", text: Binding(get: { c.address }, set: { steward.stewardConnect?.address = $0 }))
                    .field().disabled(c.signed)
            }
            FormField(L.text("应用专用密码"), hint: L.text("这个密码能登录你的邮箱，只存在这台 Mac 上，不进数据库和日志。Janus 只用它读，不发信、不改动，随时可以在 Google 那边删掉。")) {
                SecureField("xxxx xxxx xxxx xxxx", text: Binding(get: { c.password }, set: { steward.stewardConnect?.password = $0 }))
                    .field().disabled(c.signed)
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
            Text(allow["lead"].str).fixedSize(horizontal: false, vertical: true)
            if let note = allow["note"].string {
                Text(note).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            }
            if !c.signed {
                if c.busy {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text(allow["waiting"].str).foregroundStyle(Color.dim)
                    }
                } else {
                    HStack(spacing: 8) {
                        Button(allow["line"].str) { Task { await steward.connectAllow() } }.buttonStyle(.line)
                        if let url = URL(string: allow["settings"]["url"].str), !allow["settings"].isNull {
                            Button(allow["settings"]["line"].str) { openURL(url) }.buttonStyle(.line)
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
                            .foregroundStyle(check["ok"].truthy ? Color.ink : Color.you)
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
                            Text(L.text("等你在浏览器里完成…")).foregroundStyle(Color.dim)
                        }
                    }
                    Button(flow["loginLine"].str) { Task { await steward.connectLogin() } }
                        .buttonStyle(.line).disabled(c.busy)
                case "token":
                    Text(L.text("没有 OAuth 的服务器在这里填令牌：header 名（默认 Authorization）和值，值只存在本机。"))
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 8) {
                        TextField("Authorization", text: Binding(get: { c.header }, set: { steward.stewardConnect?.header = $0 }))
                            .field().frame(width: 160)
                        SecureField(L.text("值"), text: Binding(get: { c.token }, set: { steward.stewardConnect?.token = $0 }))
                            .field()
                        Button(L.text("验证")) {
                            Task { await steward.connectSend(["token": JSON(c.token), "header": JSON(c.header)]) }
                        }
                        .buttonStyle(.line).disabled(c.token.isEmpty || c.busy)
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
            Label(line, systemImage: "checkmark.circle.fill").foregroundStyle(Color.add)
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
                TextField("", text: Binding(get: { c.name }, set: { steward.stewardConnect?.name = $0 })).field()
            }
            WantField(want: c.flow?["want"] ?? .null, text: Binding(get: { c.want }, set: { steward.stewardConnect?.want = $0 }))
            if !(c.flow?["tools"].array.isEmpty ?? true) {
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
        VStack(alignment: .leading, spacing: 8) {
            Text(L.text("回答时能查")).font(.strong)
            ForEach(tools, id: \.["name"].str) { t in
                let name = t["name"].str, only = t["readOnly"].truthy, on = c.tools.contains(name)
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    CheckBox(on: on, label: name) {
                        if on { steward.stewardConnect?.tools.remove(name) } else { steward.stewardConnect?.tools.insert(name) }
                    }
                    .alignmentGuide(.firstTextBaseline) { $0[.bottom] - 4 }
                    .disabled(!only)
                    .opacity(only ? 1 : 0.45)
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 8) {
                            Text(verbatim: name).font(.mono)
                            Tag(only ? L.text("只读") : L.text("会改东西"))
                        }
                        Text(t["description"].str).font(.note).foregroundStyle(Color.faint).lineLimit(2)
                    }
                }
            }
            if let locked = c.flow?["lockedLine"].string {
                Text(locked).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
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
                Text(p["line"].str).font(.strong)
                examples(L.text("会收进的，举几条"), p["samples"].array.map { ($0["title"].str, $0["meta"].str) })
                examples(L.text("会跳过的，举几条"), p["skipped"].array.map { ($0["title"].str, $0["reason"].str) })
                Text(p["note"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
            }
        } else {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(L.text("正在看最近 7 天…")).foregroundStyle(Color.dim)
            }
        }
    }

    @ViewBuilder private func examples(_ title: String, _ rows: [(String, String)]) -> some View {
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text(title).foregroundStyle(Color.dim)
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in TwoLines(row.0, row.1) }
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
            Segmented([false, true], selection: Binding(get: { c.pasting }, set: { steward.stewardConnect?.pasting = $0 }), label: L.text("怎么加")) {
                $0 ? L.text("粘贴配置") : L.text("填地址")
            }
            if c.pasting {
                FormField(L.text("Claude 的 .mcp.json、VS Code 的 servers，或单个服务器"), hint: L.text("只认 http 和 sse；在本机用命令启动的服务器暂时不支持。")) {
                    TextArea(text: Binding(get: { c.config }, set: { steward.stewardConnect?.config = $0 }),
                             placeholder: #"{ "mcpServers": { "kb": { "type": "http", "url": "https://…" } } }"#, minHeight: 140, mono: true)
                }
            } else {
                FormField(L.text("服务器地址"), hint: L.text("要 https 地址，只有本机地址可以用 http。")) {
                    TextField("https://example.com/mcp", text: Binding(get: { c.url }, set: { steward.stewardConnect?.url = $0 }))
                        .field()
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
                TextField("", text: Binding(get: { c.name }, set: { steward.stewardConnect?.name = $0 })).field()
            }
            SettingLine(title: L.text("也收"), detail: c.collects ? L.text("收集的 Agent 定时用这些工具看一遍，收你想要的") : L.text("现在只查不收：回答你时用勾上的工具查")) {
                Toggle(L.text("也收"), isOn: Binding(get: { c.collects }, set: { steward.stewardConnect?.collects = $0 }))
            }
            if c.collects {
                WantField(want: c.flow?["want"] ?? .null, text: Binding(get: { c.want }, set: { steward.stewardConnect?.want = $0 }))
            }
        }
    }
}

/// What opens under a connected account: how it is used, what the person wants of it, today's count
/// with what the collecting agent left aside, the latest it brought in, what goes to the model, its
/// tools, and its sign-in.
struct ConnectorDetails: View {
    let steward: StewardStore
    let source: JSON
    @Environment(\.openURL) private var openURL

    private var id: String { source["id"].str }

    var body: some View {
        let c = source["connector"]
        VStack(alignment: .leading, spacing: 14) {
            if !c["use"].isNull {
                // A server of the person's own: only looked into, or collected from too, at a switch.
                HStack(spacing: 12) {
                    TwoLines(c["use"]["label"].str, c["use"]["line"].str)
                    Spacer(minLength: 0)
                    Toggle(c["use"]["label"].str, isOn: Binding(get: { c["use"]["collect"].truthy }, set: { on in
                        Task { await steward.updateStewardSource(id, ["uses": JSON(on ? "collect" : "lookup")]) }
                    }))
                }
            }
            if !c["want"].isNull { ConnectorWant(steward: steward, id: id, want: c["want"]) }
            if !c["today"].isNull { today(c["today"]) }
            if !c["recent"].array.isEmpty {
                part(L.text("最近收进")) {
                    ForEach(c["recent"].array, id: \.self) { r in
                        HStack(spacing: 10) {
                            TwoLines(r["title"].str, r["meta"].str)
                            Spacer(minLength: 6)
                            if let link = URL(string: r["link"].str), !r["link"].str.isEmpty {
                                Button(L.text("原文")) { openURL(link) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint)
                            }
                        }
                    }
                }
            }
            Labelled(rows: [
                (L.text("收什么"), c["collects"].str),
                (L.text("发给模型"), [c["egress"].str, c["model"].str].filter { !$0.isEmpty }.joined(separator: " → ")),
                (L.text("回答时能查"), (c["tools"]["on"].strings + [c["tools"]["offLine"].str]).filter { !$0.isEmpty }.joined(separator: L.text("、"))),
                (L.text("账号"), c["signed"].str),
            ].filter { !$0.1.isEmpty })
            .font(.note)
            HStack(spacing: 8) {
                if c["preset"].str == "custom", !c["tools"].isNull {
                    Button(L.text("选工具…")) { Task { await steward.connectAgain(source, at: "tools") } }
                }
                if c["signedIn"].truthy, c["status"]["kind"].str != "login" {
                    if c["canSignOut"].truthy { Button(L.text("退出登录")) { signOut() } }
                } else {
                    Button(c["signInAgain"].str) { Task { await steward.connectAgain(source, at: "login") } }
                }
            }
            .buttonStyle(.line).controlSize(.small)
        }
    }

    private func signOut() {
        guard confirm(L.text("退出「\(source["name"].str)」的登录？"),
                      L.text("收进来的内容留着，重新登录后接着收。") + " " + source["connector"]["revoke"].str,
                      ok: L.text("退出登录")) else { return }
        Task { await steward.signOutConnector(source) }
    }

    private func today(_ t: JSON) -> some View {
        let open = steward.stewardPanels.skippedOpen.contains(id)
        let skipped = t["skipped"].array
        return part(t["line"].str) {
            if !skipped.isEmpty {
                Button(open ? L.text("收起跳过的") : L.text("看跳过的")) {
                    if open { steward.stewardPanels.skippedOpen.remove(id) } else { steward.stewardPanels.skippedOpen.insert(id) }
                }
                .buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint)
            }
            if open {
                Text(t["skippedNote"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                ForEach(skipped, id: \.self) { k in
                    HStack(spacing: 10) {
                        TwoLines(k["title"].str, [k["reason"].str, k["when"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                        Spacer(minLength: 6)
                        AsyncButton(k["collectKind"].str) { await steward.collectKind(id, key: k["key"].str) }.buttonStyle(.textLink).font(.note)
                    }
                }
            }
        }
    }

    private func part<Content: View>(_ title: String, @ViewBuilder _ content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).foregroundStyle(Color.dim)
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// What a connector's status calls for, beside its line: sign in or allow again, try again, see the
/// new tools.
struct ConnectorStatusAction: View {
    let steward: StewardStore
    let source: JSON

    var body: some View {
        Group {
            switch source["connector"]["status"]["kind"].str {
            case "login": Button(source["connector"]["signInAgain"].str) { Task { await steward.connectAgain(source, at: "login") } }
            case "down": Button(L.text("再试一次")) { Task { await steward.collectSteward() } }
                .disabled(steward.view?["look"]["busy"].truthy ?? false)
            case "newTools": Button(L.text("看看")) { Task { await steward.connectAgain(source, at: "tools") } }
            default: EmptyView()
            }
        }
        .buttonStyle(.textLink).fixedSize()
    }
}

/// What the person wants of a connected account, changed in place; saved as a whole.
private struct ConnectorWant: View {
    let steward: StewardStore
    let id: String
    let want: JSON
    @Local private var text: String?

    var body: some View {
        let saved = want["text"].str
        VStack(alignment: .leading, spacing: 8) {
            WantField(want: want, text: Binding(get: { text ?? saved }, set: { text = $0 }))
            if let t = text, t != saved {
                HStack(spacing: 8) {
                    AsyncButton(L.text("保存")) {
                        await steward.setConnectorWant(id, t)
                        text = nil
                    }
                    .buttonStyle(.primary)
                    .disabled(t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    Button(L.text("还原")) { text = nil }.buttonStyle(.line)
                }
                .controlSize(.small)
            }
        }
    }
}
