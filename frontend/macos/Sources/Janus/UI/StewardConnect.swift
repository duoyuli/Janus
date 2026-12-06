import AppKit
import SwiftUI

// Connecting accounts to the steward: the sheet that goes through a preset's steps, and what a
// connector's card shows once it is there. Every line, choice, check and count is the server's
// (`setup.presets`, the connection's view, the source's `connector`); the app only lays them out.
// @project-doc docs/architecture/20261031-frontend.md#steward

/// The sheet that connects an account, step by step as its preset lists them (`steps[].key`).
struct StewardConnectSheet: View {
    let store: AppStore

    var body: some View {
        if let c = store.stewardConnect {
            SheetLayout(title: c.preset["title"].str, subtitle: c.preset["lead"].str, lead: {
                ConnectorIcon(preset: c.preset["preset"].str, size: 30)
            }, content: {
                VStack(alignment: .leading, spacing: 16) {
                    ConnectSteps(steps: c.steps.map { $0["label"].str }, at: c.step)
                    step(c)
                    if let e = c.error ?? c.flow?["error"].string {
                        Note(text: e, tone: .red)
                    }
                }
            }, footer: {
                if c.step > 0 {
                    Button(L.text("上一步")) { store.stewardConnect?.step -= 1 }.disabled(c.busy)
                }
                Spacer(minLength: 0)
                Button(L.text("取消")) { Task { await store.connectCancel() } }.keyboardShortcut(.cancelAction)
                Button(primary(c)) { Task { await store.connectNext() } }
                    .buttonStyle(.primary).keyboardShortcut(.defaultAction)
                    .disabled(c.busy || !c.ready)
            })
            .frame(width: 600, height: 620)
        }
    }

    @ViewBuilder private func step(_ c: StewardConnect) -> some View {
        switch c.key {
        case "about": ConnectAbout(say: c.preset["say"].array)
        case "token": ConnectToken(store: store, c: c)
        case "client": ConnectGoogleClient(store: store, c: c)
        case "login", "check": ConnectLogin(store: store, c: c)
        case "reads": ConnectReads(store: store, c: c)
        case "preview": ConnectPreview(c: c)
        case "address": ConnectAddress(store: store, c: c)
        case "tools": ConnectTools(store: store, c: c)
        default: ConnectUse(store: store, c: c)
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

/// The token GitHub signs in with: made on GitHub with read-only rights, pasted here and checked.
private struct ConnectToken: View {
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L.text("在 GitHub 上新建一个细粒度令牌，权限都选只读（Contents、Issues、Pull requests、Metadata 和 Notifications 的 Read），选好过期时间后生成，粘贴到这里。"))
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Button(L.text("在浏览器里打开 GitHub 的新建令牌页")) {
                NSWorkspace.shared.open(URL(string: "https://github.com/settings/personal-access-tokens/new")!)
            }
            .buttonStyle(.link)
            FormField(L.text("令牌"), hint: L.text("只存在这台 Mac 上，不进数据库和日志。")) {
                HStack {
                    SecureField("github_pat_…", text: Binding(get: { c.token }, set: { store.stewardConnect?.token = $0 }))
                        .textFieldStyle(.roundedBorder)
                    Button(L.text("验证")) { Task { await store.connectSend(["token": JSON(c.token)]) } }
                        .disabled(c.token.isEmpty || c.busy)
                }
            }
            SignedLine(c: c)
        }
    }
}

/// The person's own Google client, which Gmail signs in with: made once in Google Cloud.
private struct ConnectGoogleClient: View {
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L.text("Google 不给 Janus 统一的客户端，要用你自己的。只做一次，大约 5 分钟："))
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 8) {
                step(1, L.text("在 Google Cloud 控制台新建一个项目。"), "https://console.cloud.google.com/projectcreate")
                step(2, L.text("在 API 库里启用 Gmail API 和 Gmail MCP API。"), "https://console.cloud.google.com/apis/library/gmail.googleapis.com")
                step(3, L.text("在 OAuth 同意屏幕里选「外部」，把自己加为测试用户；用久了就发布为「正式」，否则 7 天后要重新登录。"), "https://console.cloud.google.com/auth/overview")
                step(4, L.text("在凭据页新建 OAuth 客户端 ID，类型选「桌面应用」，复制客户端 ID 和密钥。"), "https://console.cloud.google.com/auth/clients")
            }
            FormField(L.text("客户端 ID")) {
                TextField("…apps.googleusercontent.com", text: Binding(get: { c.clientId }, set: { store.stewardConnect?.clientId = $0 }))
                    .textFieldStyle(.roundedBorder)
            }
            FormField(L.text("客户端密钥"), hint: L.text("只存在这台 Mac 上。")) {
                SecureField("GOCSPX-…", text: Binding(get: { c.clientSecret }, set: { store.stewardConnect?.clientSecret = $0 }))
                    .textFieldStyle(.roundedBorder)
            }
        }
    }

    private func step(_ n: Int, _ text: String, _ link: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(verbatim: "\(n).").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
            Text(text).font(.callout).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            Button(L.text("打开")) { NSWorkspace.shared.open(URL(string: link)!) }.buttonStyle(.link)
        }
    }
}

/// Signing in in the browser (OAuth), or what checking a server of the person's own found, with a
/// token to give when it asks for one.
private struct ConnectLogin: View {
    let store: AppStore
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
                    Button(L.text("在浏览器里登录 \(flow["host"].str)")) { Task { await store.connectLogin() } }
                        .disabled(c.busy)
                    if c.preset["preset"].str == "gmail" {
                        Text(L.text("会看到「Google 尚未验证此应用」：这是你刚建的客户端，点「继续」。只会请求读邮件的权限。"))
                            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                case "token":
                    Text(L.text("没有 OAuth 的服务器在这里填令牌：header 名（默认 Authorization）和值，值只存在本机。"))
                        .font(.callout).fixedSize(horizontal: false, vertical: true)
                    HStack {
                        TextField("Authorization", text: Binding(get: { c.header }, set: { store.stewardConnect?.header = $0 }))
                            .textFieldStyle(.roundedBorder).frame(width: 160)
                        SecureField(L.text("值"), text: Binding(get: { c.token }, set: { store.stewardConnect?.token = $0 }))
                            .textFieldStyle(.roundedBorder)
                        Button(L.text("验证")) {
                            Task { await store.connectSend(["token": JSON(c.token), "header": JSON(c.header)]) }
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

/// What it collects and what it leaves aside, its name, and (for a preset) the tools it may
/// look things up with while answering.
private struct ConnectReads: View {
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        let reads = c.flow?["reads"] ?? .null
        VStack(alignment: .leading, spacing: 14) {
            FormField(L.text("名字")) {
                TextField("", text: Binding(get: { c.name }, set: { store.stewardConnect?.name = $0 })).textFieldStyle(.roundedBorder)
            }
            group(L.text("收"), reads["collect"].array)
            group(L.text("跳过"), reads["skip"].array)
            Toggle(isOn: Binding(get: { c.titlesOnly }, set: { store.stewardConnect?.titlesOnly = $0 })) {
                Text(L.text("只收发件人和标题，不收正文"))
            }
            Text(L.text("验证码、密码重置、银行和支付的内容永远不读，对所有来源都生效；在「设置 › 管家 › 隐私」里改。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if !(c.flow?["tools"].array.isEmpty ?? true) {
                Divider()
                ConnectTools(store: store, c: c)
            }
        }
    }

    @ViewBuilder private func group(_ title: String, _ rows: [JSON]) -> some View {
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text(title).font(.callout.weight(.semibold))
                ForEach(rows, id: \.self) { r in
                    Toggle(isOn: Binding(get: { c.reads.contains(r["read"].str) }, set: { on in
                        if on { store.stewardConnect?.reads.insert(r["read"].str) } else { store.stewardConnect?.reads.remove(r["read"].str) }
                    })) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(r["label"].str)
                            if !r["sub"].str.isEmpty { Text(r["sub"].str).font(.caption).foregroundStyle(.secondary) }
                        }
                    }
                }
            }
        }
    }
}

/// The server's tools: the read-only ones to turn on, the others named and locked.
private struct ConnectTools: View {
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        let tools = c.flow?["tools"].array ?? []
        VStack(alignment: .leading, spacing: 6) {
            Text(L.text("回答时能查")).font(.callout.weight(.semibold))
            ForEach(tools, id: \.["name"].str) { t in
                Toggle(isOn: Binding(get: { c.tools.contains(t["name"].str) }, set: { on in
                    if on { store.stewardConnect?.tools.insert(t["name"].str) } else { store.stewardConnect?.tools.remove(t["name"].str) }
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

/// What collecting would bring in over the last seven days, as set.
private struct ConnectPreview: View {
    let c: StewardConnect

    var body: some View {
        if let p = c.preview {
            VStack(alignment: .leading, spacing: 12) {
                Text(p["line"].str).font(.headline)
                if !p["parts"].array.isEmpty {
                    FlowLayout(spacing: 6) {
                        ForEach(p["parts"].array, id: \.self) { part in Pill("\(part["label"].str) \(part["count"].int ?? 0)") }
                    }
                }
                if !p["samples"].array.isEmpty {
                    Text(L.text("会收进的，举几条")).font(.callout.weight(.semibold))
                    ForEach(p["samples"].array, id: \.self) { s in
                        VStack(alignment: .leading, spacing: 1) {
                            Text(s["title"].str).font(.callout)
                            Text(s["meta"].str).font(.caption).foregroundStyle(.secondary)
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
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("", selection: Binding(get: { c.pasting }, set: { store.stewardConnect?.pasting = $0 })) {
                Text(L.text("填地址")).tag(false)
                Text(L.text("粘贴配置")).tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().fixedSize()
            if c.pasting {
                FormField(L.text("Claude 的 .mcp.json、VS Code 的 servers，或单个服务器"), hint: L.text("只认 http 和 sse；在本机用命令启动的服务器暂时不支持。")) {
                    TextArea(text: Binding(get: { c.config }, set: { store.stewardConnect?.config = $0 }),
                             placeholder: #"{ "mcpServers": { "kb": { "type": "http", "url": "https://…" } } }"#, minHeight: 140, mono: true)
                }
            } else {
                FormField(L.text("服务器地址"), hint: L.text("要 https 地址，只有本机地址可以用 http。")) {
                    TextField("https://example.com/mcp", text: Binding(get: { c.url }, set: { store.stewardConnect?.url = $0 }))
                        .textFieldStyle(.roundedBorder)
                }
            }
        }
    }
}

/// Its name, and how it is used: looked into while answering (collecting is for the presets).
private struct ConnectUse: View {
    let store: AppStore
    let c: StewardConnect

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            FormField(L.text("名字")) {
                TextField("", text: Binding(get: { c.name }, set: { store.stewardConnect?.name = $0 })).textFieldStyle(.roundedBorder)
            }
            Label(L.text("只查不收：回答你时用勾上的工具查，回答下面写明查了几次"), systemImage: "magnifyingglass").font(.callout)
            Label(L.text("定时看一遍、收它的内容：之后的版本再做"), systemImage: "clock").font(.callout).foregroundStyle(.secondary)
        }
    }
}

/// A connector's mark: its service's, or a server's.
struct ConnectorIcon: View {
    let preset: String
    var size: CGFloat = 16

    var body: some View {
        Image(systemName: symbol).font(.system(size: size * 0.6)).foregroundStyle(.secondary)
            .frame(width: size, height: size).accessibilityHidden(true)
    }

    private var symbol: String {
        switch preset {
        case "github": "chevron.left.forwardslash.chevron.right"
        case "gmail": "envelope"
        case "notion": "doc.text"
        default: "server.rack"
        }
    }
}

/// What a connector's card shows once opened: what it reads, the notes on mail another connector
/// collects, today's count and what it left aside, the latest it collected, what goes to the
/// model, its tools, and its account.
struct ConnectorDetails: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let c = source["connector"]
        let id = source["id"].str
        VStack(alignment: .leading, spacing: 10) {
            row(L.text("读什么")) {
                Text(c["reads"].str).font(.callout).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                Button(L.text("改…")) { Task { await store.connectAgain(source, at: "reads") } }.buttonStyle(.link)
            }
            ForEach(c["dedupe"].array, id: \.self) { d in
                Note(text: d["line"].str) {
                    Button(d["action"].str) { Task { await store.updateStewardSource(id, ["both": d["both"]]) } }.buttonStyle(.link)
                }
            }
            if !c["today"].isNull {
                let open = store.stewardSkippedOpen.contains(id)
                let skipped = c["today"]["skipped"].array
                row(L.text("今天")) {
                    Text(c["today"]["line"].str).font(.callout)
                    if !c["today"]["parts"].array.isEmpty {
                        Text(verbatim: c["today"]["parts"].array.map { "\($0["label"].str) \($0["count"].int ?? 0)" }.joined(separator: " · "))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 8)
                    if !skipped.isEmpty {
                        Button(open ? L.text("收起跳过的") : L.text("看跳过的")) {
                            if open { store.stewardSkippedOpen.remove(id) } else { store.stewardSkippedOpen.insert(id) }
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
                                    Text(verbatim: [k["who"].str, k["why"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer(minLength: 8)
                                if !k["allow"].isNull {
                                    Button(k["allow"]["line"].str) { Task { await store.allowSkipped(id, why: k["allow"]["why"]) } }.buttonStyle(.link)
                                } else if let s = k["settings"].string {
                                    Button(s) { store.openSettings(SettingsSection.privacy) }.buttonStyle(.link)
                                }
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
                                    Button(L.text("原文 ↗")) { NSWorkspace.shared.open(link) }.buttonStyle(.link)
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
                        Text(verbatim: c["tools"]["on"].strings.joined(separator: "、")).font(.system(.caption, design: .monospaced))
                        if let off = c["tools"]["offLine"].string { Text(off).font(.caption).foregroundStyle(.secondary) }
                    }
                    Spacer(minLength: 8)
                    if c["preset"].str == "custom" {
                        Button(L.text("选工具…")) { Task { await store.connectAgain(source, at: "tools") } }.buttonStyle(.link)
                    }
                }
            }
            row(L.text("账号")) {
                Text(c["signed"].str).font(.callout).foregroundStyle(.secondary)
                Spacer(minLength: 8)
                if c["signedIn"].truthy, c["status"]["kind"].str != "login" {
                    Button(L.text("退出登录")) {
                        guard confirm(L.text("退出「\(source["name"].str)」的登录？"),
                                      L.text("收进来的内容留着，重新登录后接着收。") + " " + source["connector"]["revoke"].str,
                                      ok: L.text("退出登录")) else { return }
                        Task { await store.signOutConnector(source) }
                    }.buttonStyle(.link)
                } else {
                    Button(L.text("重新登录")) { Task { await store.connectAgain(source, at: "login") } }.buttonStyle(.link)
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

/// The buttons a connector's status calls for, beside its line: sign in again, try again, see
/// the new tools.
struct ConnectorStatusAction: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        switch source["connector"]["status"]["kind"].str {
        case "login": Button(L.text("重新登录")) { Task { await store.connectAgain(source, at: "login") } }
        case "down": Button(L.text("再试一次")) { Task { await store.collectSteward() } }
        case "newTools": Button(L.text("看看")) { Task { await store.connectAgain(source, at: "tools") } }
        default: EmptyView()
        }
    }
}
