import JanusBase
import JanusDesign
import JanusPeople
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// The start page: one sentence that says where and who (each picked in place), the box to write in,
/// where the work happens, and the people. One person makes it a chat, several a team's task.
package struct StartView: View {
    let store: AppStore
    let start: StartStore
    let place: StartPlace
    @Local private var picking = false
    @Local private var placing = false
    @Local private var adding = false
    @Local private var picker = SuggestionPicker()
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.sendKey) private var sendKey

    package init(store: AppStore, start: StartStore, place: StartPlace) {
        self.store = store
        self.start = start
        self.place = place
    }

    package var body: some View {
        VStack(spacing: 6) {
            bar
            GeometryReader { page in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        hero
                        sentence.padding(.bottom, 18)
                        box
                        if let p = start.draft?.place, start.project != nil { under(p).padding(.top, 6) }
                        CrewPart(store: store, start: start, adding: $adding).padding(.top, 18)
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
        .onAppear { start.enter(place) }
        .onChange(of: place) { start.enter(place) }
        // What the server says follows everything it depends on: what is picked here, the agents, what
        // was put right in the settings, which cover this page and leave it as it was, and what else
        // is at work: who begins next to another gets a copy. It says it in the app's language.
        .task(id: [start.body, .array(store.agents), JSON(store.showingSettings), start.others, JSON(L.serverLanguage)], debounce: .milliseconds(60)) { await start.readDraft() }
    }

    private var bar: some View {
        Bar {
            if case .project(let id) = place, let p = store.project(id) {
                Crumb(p.name) { store.open(.project(id)) }
                Text(L.text("新建")).font(.strong)
            } else {
                Text(place == .loose ? L.text("临时对话") : L.text("新建")).font(.strong)
            }
        }
    }

    // MARK: The people, large

    private var hero: some View {
        let who = start.who
        let faces: [(id: String, person: Person, size: CGFloat, again: Bool)] = {
            guard let who else { return [] }
            if let one = who.one { return [("0", store.person(one), 56, false)] }
            guard let crew = store.crew(who) else { return [] }
            return crew.people.flatMap { seat in
                (0..<(seat.who == crew.lead ? 1 : seat.clones)).map { i in
                    ("\(seat.who.id)-\(i)", store.person(seat.who), seat.who == crew.lead ? 56 : 40, i > 0)
                }
            }
        }()
        return HStack(alignment: .bottom, spacing: 8) {
            ForEach(faces.prefix(12), id: \.id) { f in
                Face(f.person, size: f.size).opacity(f.again ? 0.55 : 1)
                    .transition(still ? .opacity : .scale(scale: 0.4).combined(with: .opacity))
            }
        }
        .frame(minHeight: 56, alignment: .bottomLeading)
        .padding(.bottom, 18)
        .animation(Motion.quick, value: faces.map(\.id))
        .accessibilityHidden(true)
    }

    // MARK: Where and who, in a sentence

    private var sentence: some View {
        let who = start.who.map(store.name) ?? L.text("还没有人")
        // The names' places in the sentence, which differ by language.
        let project = "\u{FFFC}", person = "\u{FFFD}"
        let line = start.project != nil ? L.text("在 \(project) 里，交给 \(person)")
            : place == .loose ? L.text("开一个临时对话，和 \(person) 聊") : L.text("开一个 \(project)，和 \(person) 聊")
        return FlowLayout(spacing: 8, lines: 6) {
            ForEach(Array(pieces(line).enumerated()), id: \.offset) { _, piece in
                switch piece {
                case project: projectToken
                case person: token(who, label: L.text("谁来做：\(who)"), id: "start.who") { picking.toggle() }
                        .picker(isPresented: $picking, width: 330) {
                            WhoList(store: store, who: start.who, teams: start.project != nil, gather: start.project != nil && start.draft?.takesOthers == true ? gather : nil) { w in
                                start.pick(w)
                                picking = false
                            }
                        }
                default: Text(piece)
                }
            }
        }
        .font(.display)
    }

    /// `line` cut at the places of the names.
    private func pieces(_ line: String) -> [String] {
        line.reduce(into: [""]) { parts, c in
            if c == "\u{FFFC}" || c == "\u{FFFD}" { parts += [String(c), ""] } else { parts[parts.count - 1].append(c) }
        }
        .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    @ViewBuilder private var projectToken: some View {
        let name = start.project?.name ?? L.text("临时对话")
        if case .project = place {
            Text(name)
        } else {
            token(name, label: L.text("在哪里：\(name)"), id: "start.project") { placing.toggle() }
                .picker(isPresented: $placing, width: 290) {
                    ForEach(store.projects) { p in
                        PickRow(title: p.name, detail: L.tilde(p.path), on: start.project?.id == p.id) { place(p.id) }
                    }
                    if !store.projects.isEmpty { PickDivider() }
                    PickRow(title: L.text("临时对话"), detail: L.text("不放进任何项目"), on: start.project == nil) { place(nil) }
                    PickRow(title: L.text("新建项目…")) {
                        placing = false
                        store.show(.newProject)
                    }
                }
        }
    }

    private func place(_ id: String?) {
        start.pick(project: id)
        placing = false
    }

    private func token(_ name: String, label: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 7) {
                Text(name).fontWeight(.semibold).lineLimit(1)
                Image(systemName: "chevron.down").font(.icon(.small, .semibold)).opacity(0.6)
            }
            .padding(.leading, 11).padding(.trailing, 9)
            .background(Color.up2, in: RoundedRectangle(cornerRadius: Radius.field))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.field)
        .accessibilityLabel(label)
        .accessibilityIdentifier(id)
    }

    /// Put a team together: whoever is picked now stays in it, and everyone can be ticked.
    private func gather() {
        picking = false
        var crew = start.team ?? Crew(lead: nil, seats: start.who?.one.map { [Seat(who: $0)] } ?? [])
        crew.preset = nil
        start.pick(.team(store.settled(crew)))
        // The list hangs on the team's own button, which shows once there is a team.
        Task { adding = true }
    }

    // MARK: The box

    private var box: some View {
        let one = start.who?.one.map { store.person($0).name }
        let text = Binding(get: { start.text }, set: { start.text = $0 }), caret = Binding(get: { start.caret }, set: { start.caret = $0 })
        return Composer(text: text, images: Binding(get: { start.images }, set: { start.images = $0 }),
                        placeholder: one.map { L.text("想让 \($0) 做什么？") } ?? L.text("想要什么结果？写清楚怎样算完成，负责人会拆开派下去。"),
                        disabled: start.starting, minHeight: 76, focus: start.prepared, focusOnAppear: true, caret: caret,
                        onNavigate: { picker.handle($0, draft: text, caret: caret, enter: { if sendKey == .returnKey { send() } }) }, large: true) { send() } footer: {
            HStack(spacing: 2) {
                if one != nil {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 2) {
                            ForEach(start.draft?.controls ?? []) { c in ControlMenu(control: c) { start.controls[c.id] = $0 } }
                        }
                    }
                } else {
                    Text(L.text("每个人用自己的模型和权限")).font(.note).foregroundStyle(Color.faint).padding(.leading, 4)
                }
                Spacer(minLength: 10)
                SendButton(label: L.text("开始"), enabled: start.hindrance == nil && !start.starting, busy: start.starting) { send() }
                    .help(start.hindrance ?? L.text("开始"))
            }
        }
        // Under it, over what follows: the page stays where it is, and so does the line being written.
        .overlay(alignment: .bottom) {
            Suggestions(offered: start.project == nil || start.starting ? nil : start.suggestions, draft: text, caret: caret, picker: picker)
                .overOthers()
                .alignmentGuide(.bottom) { $0[.top] - 6 }
        }
        .zIndex(1)
        // Another project's files are others.
        .onChange(of: start.project?.id) { start.suggest() }
    }

    private func send() { Task { await start.start() } }

    // MARK: Where the work happens

    private func under(_ p: StartDraft.Place) -> some View {
        FlowLayout(spacing: 2, lines: 2) {
            fact("folder", L.tilde(p.folder), mono: true)
            if let b = p.branch { fact("arrow.triangle.branch", b, mono: true) }
            fact(p.copy ? "square.on.square" : "pencil", p.line)
            if let u = start.draft?.uncommitted {
                if u.canCarry {
                    Toggle(isOn: Binding(get: { start.carry }, set: { start.carry = $0 })) { Text(u.line) }
                        .toggleStyle(.checkbox).font(.note).foregroundStyle(Color.dim).padding(.horizontal, 8).frame(minHeight: 26)
                        .help(u.files.joined(separator: "\n"))
                } else {
                    fact(nil, u.line).help(u.files.joined(separator: "\n"))
                }
            }
        }
    }

    private func fact(_ symbol: String?, _ text: String, mono: Bool = false) -> some View {
        HStack(spacing: 5) {
            if let symbol { Image(systemName: symbol).font(.icon(.small)).frame(width: 14) }
            Text(text).font(mono ? .mono : .note).lineLimit(1).truncationMode(.middle)
        }
        .foregroundStyle(Color.dim).padding(.horizontal, 8).frame(minHeight: 26)
    }
}

/// Who does it, under the box: one person said in a line, or the team to change in place, with what
/// is worth knowing before it starts.
private struct CrewPart: View {
    let store: AppStore
    let start: StartStore
    @Binding var adding: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if start.project == nil {
                line(L.text("在一个单独的空文件夹里聊。聊到要动手时，可以放进项目，再拉人一起做。"))
            } else if let team = start.team {
                head(team).padding(.bottom, 8)
                CrewRows(store: store, crew: binding(team), leadSaid: true)
            } else if let one = start.who?.one {
                HStack(spacing: 12) {
                    line(L.text("\(store.person(one).name) 一个人做，你们直接对话。"))
                    if start.draft?.takesOthers == true {
                        AddPeople(store: store, title: L.text("拉人一起做"), crew: binding(store.settled(Crew(lead: one, seats: [Seat(who: one)]))), open: $adding, link: true)
                            .font(.note)
                    }
                }
            }
            ForEach(start.draft?.warnings ?? [], id: \.self) { w in line(w).padding(.top, 6) }
            ForEach(start.draft?.quota ?? []) { q in quota(q).padding(.top, 10) }
            ForEach(start.draft?.problems ?? [], id: \.self) { FixLine(store: store, fix: $0).padding(.top, 10) }
        }
        .font(.note)
    }

    private func line(_ text: String) -> some View {
        Text(text).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
    }

    private func binding(_ crew: Crew) -> Binding<Crew> {
        Binding(get: { crew }, set: { start.pick($0) })
    }

    /// The team's name, and what can be done with it: a preset changed for this once goes back or
    /// is saved, a team put together is kept.
    private func head(_ crew: Crew) -> some View {
        let base = crew.preset.flatMap(store.preset) ?? { if case .preset(let id)? = start.who { return store.preset(id) } else { return nil } }()
        let changed = base.map { !$0.crew.same(crew) } ?? false
        return HStack(spacing: 12) {
            Text(base.map { changed ? L.text("\($0.name)，这次改过") : $0.name } ?? L.text("临时队伍")).font(.section)
            if let base, changed {
                AsyncButton(L.text("更新预设")) { await update(base, crew) }.buttonStyle(.textLink)
                Button(L.text("另存为新预设")) { keep(crew) }.buttonStyle(.textLink)
                Button(L.text("还原")) { start.pick(.preset(base.id)) }.buttonStyle(.textLink)
            } else if base == nil {
                Button(L.text("存为预设")) { keep(crew) }.buttonStyle(.textLink).disabled(store.leadProblem(crew) != nil || crew.sessions < 2)
            }
            Spacer(minLength: 8)
            AddPeople(store: store, title: L.text("加人"), crew: binding(crew), open: $adding)
        }
    }

    private func keep(_ crew: Crew) {
        var crew = crew
        crew.preset = nil
        store.show(.preset(PresetDraft(crew: crew)))
    }

    private func update(_ preset: Preset, _ crew: Crew) async {
        do {
            try await store.save(.presets, PresetDraft(id: preset.id, name: preset.name, crew: crew).body)
            start.pick(.preset(preset.id))
            store.show(L.text("已更新「\(preset.name)」"))
        } catch { store.fail(error) }
    }

    /// An Agent that was out of quota when last used: who stands in, and the other way round.
    private func quota(_ q: StartDraft.Quota) -> some View {
        let swapped = start.draft?.swap[q.agent] != nil
        return HStack(spacing: 10) {
            line(swapped ? q.swappedLine : q.line)
            if let instead = q.instead {
                Button(swapped ? L.text("还是用 \(q.name)") : L.text("改用 \(q.insteadName)")) {
                    var swap = start.draft?.swap ?? [:]
                    swap[q.agent] = swapped ? nil : instead
                    start.swap = swap
                }
                .buttonStyle(.textLink)
            }
        }
    }
}

/// Something in the way, with the button that goes where it is put right.
package struct FixLine: View {
    let store: AppStore
    let fix: Fix
    package init(store: AppStore, fix: Fix) {
        self.store = store
        self.fix = fix
    }

    package var body: some View {
        HStack(spacing: 10) {
            Text(fix.text).foregroundStyle(Color.you).fixedSize(horizontal: false, vertical: true)
            if let action = fix.action, let tab = fix.tab.flatMap(AppStore.SettingsTab.init) {
                Button(action) { store.openSettings(tab) }.buttonStyle(.textLink)
            }
        }
        .font(.note)
    }
}
