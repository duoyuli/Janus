import AppKit
import SwiftUI

/// `state <name>`: what the app shows, written to `<name>.json` for the end-to-end test.
extension Snapshots {
    /// What the app shows, for checks that a picture cannot make: the inbox, the menu bar,
    /// the settings it loaded, and what it derived for the open run (the end-to-end test
    /// compares these with the server, docs/operations/20261206-e2e_tests.md#product_e2e).
    static func state(_ name: String, store: AppStore, model: AppModel, dir: String) {
        let entries = { (xs: [InboxEntry]) in
            JSON.array(xs.map { ["key": JSON($0.key), "run": JSON($0.run), "kind": JSON($0.kind?.rawValue), "title": JSON($0.title), "sub": JSON($0.sub),
                                 "canWait": JSON($0.canWait), "actions": JSON($0.actions.map(\.label))] })
        }
        let ids = { (xs: [JSON]) in JSON.array(xs.map { ["id": $0["id"], "phase": $0["phase"], "pill": $0["pill"], "status": $0["status"], "label": JSON(runLabel($0).0), "origin": $0["origin"], "loopId": $0["loopId"]] }) }
        // Runs as a list draws them: also how many wait in each (the sidebar's number beside a
        // chat) and the pill a run record shows (`RunRows.label`).
        let runRows = { (xs: [JSON]) in JSON.array(zip(ids(xs).array, xs).map { row, r in
            var row = row
            row["waiting"] = JSON(store.inbox.waiting(run: r["id"].str))
            row["shown"] = JSON(RunRows.label(r, store: store).0)
            row["origin"] = r["origin"]
            // A chat in a project has the project's name at the row's end.
            row["project"] = r["project"]
            return row
        }) }
        var j: JSON = [
            "screen": JSON(String(describing: store.screen)), "settings": JSON(store.showingSettings),
            "toast": store.toast.map { JSON($0) } ?? .null,
            // What went wrong, shown until closed (`AppStore.fail`).
            "problems": JSON.array(store.problems.map(\.json)),
            // 返回 and 前进: the pages each way, as the screen above is written.
            "history": ["back": JSON.array(store.backStack.map { JSON(String(describing: Optional($0))) }),
                        "forward": JSON.array(store.forwardStack.map { JSON(String(describing: Optional($0))) }), "canGoBack": JSON(store.canGoBack)],
            "settingsTab": JSON(store.settingsTab.rawValue),
            // The demonstration over the window, if it shows (`tourState`).
            "tour": tourState(store),
            // Which sheet of a team is open: its settings or its shared context.
            "editingTeam": store.editingTeam?["id"] ?? .null, "editingSharedContext": store.editingSharedContext?["id"] ?? .null,
            // 本机环境 as the settings page shows it: tools found, others found, what is shared.
            "hostEnv": store.hostEnv.value.map { ["hidden": JSON.array(store.hostHidden.map(JSON.init)), "defaults": $0["defaults"], "janusHome": $0["janusHome"]] } ?? .null,
            // 手机访问 as the settings page shows it: the switch and the paired devices.
            "phoneAccess": store.phoneAccess.value ?? .null, "devices": JSON.array(store.devices),
            "hostTry": store.hostTry ?? .null, "permissionsReview": JSON(model.permissions.reviewPresented),
            "pending": entries(store.inbox.pending), "later": entries(store.inbox.later),
            // The inbox's 「干活中」 group, by run id.
            "working": JSON.array(store.goalsAtWork.map { $0["id"] }),
            "dock": JSON(NSApp.activationPolicy() == .regular),
            // Windows with a sheet on them (`close-sheet` waits for none).
            "sheets": JSON(sheets),
            "windows": JSON(NSApp.windows.filter { $0.isVisible && $0.canBecomeMain }.count),
            // Whether every composer of the main window lies inside it (null without one): a part
            // that pushes the page past the window takes the composer out of view.
            "composerInWindow": composerInWindow(),
            // Where the main window lays out its sidebar and the page beside it (`PageProbe`): both
            // fill the window's height whatever the page shows.
            "mainLayout": PageProbe.json,
            // The pages the app opened in the browser, oldest first: published ones and 「打开」.
            "artifactsOpened": JSON.array(store.artifactsOpened.map { JSON($0.absoluteString) }),
            // The newest review window: its list as headed, whether it can be searched, and each
            // listed file with the lines it shows (null while its hunks are not read).
            "review": DiffWindow.reviews.last.map { r -> JSON in
                let error = r.list.problem.map { JSON($0.title) } ?? .null
                guard let list = r.list.value else { return ["path": JSON(r.output.path), "error": error] }
                return ["path": JSON(r.output.path), "error": error, "query": JSON(r.query),
                        "heading": JSON(list.heading(searching: !r.query.isEmpty)), "searchable": JSON(list.searchable(r.query)),
                        "total": JSON(list.total), "matched": JSON(list.matched),
                        "files": JSON.array(list.files.map { f in
                            ["id": JSON(f.id), "path": JSON(f.path), "lines": JSON(f.lines), "cut": JSON(f.cut),
                             "shown": f.hunks.map { JSON($0.reduce(0) { $0 + $1.lines.count }) } ?? .null]
                        })]
            } ?? .null,
            "agents": ids(store.agents), "employees": ids(store.employees.map(\.json)), "teams": ids(store.teams.map(\.json)), "runs": ids(store.runs),
            "claudeEnvironments": .object(Dictionary(uniqueKeysWithValues: store.agents.filter {
                store.envAuth($0["kind"].str, $0["auth"].str)
            }.map { ($0["id"].str, $0["envText"]) })),
            // The open agent editor's environment text, as the person sees it.
            "agentEditorEnv": store.agentEditorEnv.map(JSON.init) ?? .null,
            "chats": runRows(store.chats),
            // The new-chat page as shown: who with, its name and permission mode, the controls
            // it starts with as labelled, the project
            // and the server's line and warnings for it, and the recent projects.
            "newChat": { () -> JSON in
                let pick = store.chatPick
                let (name, permission) = store.chatLabel(pick)
                return ["with": JSON(pick.stored), "name": JSON(name), "permission": JSON(permission), "project": JSON(store.chatProject),
                        "controls": JSON.array(store.chatControls.map { JSON($0.label) }),
                        "line": store.chatProjectNote?["line"] ?? .null, "warnings": store.chatProjectNote?["warnings"] ?? .array([]),
                        "projects": JSON.array(store.chatProjects.map { $0["name"] }), "draft": JSON(store.chatDraft)]
            }(),
            // Each chat's title as the sidebar has it (its first message; empty before one).
            "chatTitles": .object(Dictionary(store.chats.map { ($0["id"].str, $0["goal"]) }, uniquingKeysWith: { a, _ in a })),
            // Every team's Loops as the app shows them: what each is doing and how it reads.
            "loops": JSON.array(store.loops.map {
                ["id": $0["id"], "solo": $0["solo"], "team": $0["team"], "name": $0["name"], "phase": $0["status"]["phase"],
                 "wakes": $0["status"]["wakes"], "label": JSON(LoopText.phase($0).0),
                 "schedule": JSON(LoopText.schedule($0)), "asked": LoopText.asked($0).map(JSON.init) ?? .null]
            }),
            // The steward's page as the app last read it, and the tab shown.
            "steward": store.steward ?? .null, "stewardPage": JSON(store.stewardPage.rawValue), "stewardBackstage": JSON(store.stewardBackstage.rawValue),
            // The connect sheet: the step shown, the connection as the server last said, the
            // preview, what the person wants collected as typed, and why the last request was refused.
            "stewardConnect": store.stewardConnect.map { c in
                ["preset": c.preset["preset"], "step": JSON(c.key), "ready": JSON(c.ready), "busy": JSON(c.busy), "want": JSON(c.want),
                 "flow": c.flow ?? .null, "preview": c.preview ?? .null, "error": c.error?.json ?? .null]
            } ?? .null,
            "stewardSkippedOpen": JSON.array(store.stewardPanels.skippedOpen.sorted().map { JSON($0) }),
            "stewardSourcesOpen": JSON.array(store.stewardPanels.sourcesOpen.sorted().map { JSON($0) }),
            "stewardGoalDraft": store.stewardGoalDraft.map { JSON($0) } ?? .null,
            "stewardPlan": store.stewardPlan.map { JSON($0) } ?? .null,
            // The form connecting the wiki to a Git repository: the address, and the lines of the last test.
            "stewardWikiRemote": store.stewardWikiRemote.map { f in
                ["url": JSON(f.url), "testing": JSON(f.testing), "checks": JSON.array(f.checks)]
            } ?? .null,
            // The wiki page open (its name, and the page as the app last read it), and the
            // follow-up opened to send (`id`, `goal`, and `team`, or `project` and `with` for a chat).
            "stewardWikiName": store.stewardWikiName.map { JSON($0) } ?? .null, "stewardWikiPage": store.stewardWikiPage ?? .null,
            "stewardSend": store.stewardSend.map { s in
                var out: JSON = ["id": JSON(s.id), "goal": JSON(s.goal)]
                switch s.to {
                case .team(let id, _): out["team"] = JSON(id)
                case .chat(let project, let with): out["project"] = JSON(project); out["with"] = JSON(with.stored)
                }
                return out
            } ?? .null,
            // The guide: whether it shows and was seen, the line it gives to copy, the app's
            // language, and the first steps the server counts.
            "guide": ["shown": JSON(store.guideShown), "seen": JSON(store.guide.seen), "prompt": store.byAgent["prompt"], "language": JSON(L.serverLanguage),
                      "steps": JSON.array(store.getStarted.map { ["id": JSON($0.step.rawValue), "text": JSON($0.text), "done": JSON($0.done)] })],
            // 「让 Agent 来配置」: where its popover is open and the line it shows and copies.
            "agentSetup": ["open": store.agentSetupOpen.map { JSON($0.rawValue) } ?? .null, "prompt": store.byAgent["prompt"]],
            // 反馈: whether its pane is open, what is written in it and the GitHub page it last opened.
            "feedback": ["open": JSON(store.showingSettings && store.settingsTab == .about), "text": JSON(store.feedbackText),
                         "link": store.feedbackLink.map { JSON($0.absoluteString) } ?? .null,
                         "clipboard": JSON(store.feedbackClipboard)],
            "stewardDraft": JSON(store.stewardDraft), "stewardImages": JSON.array(store.stewardImages.map { ["id": JSON($0.id.uuidString), "name": JSON($0.name)] }),
            // What the conversation shows while the steward is at work: the line and how long so far.
            "stewardWorking": store.steward.flatMap { StewardConversation.workingLine($0, now: Date()) }.map { JSON($0) } ?? .null,
            // The picture shown large: how far it is zoomed, between the whole picture and the
            // closest, and where the middle of what shows is on it (0 to 1 across and up).
            "largeImage": ZoomScrollView.shown.map { v -> JSON in
                let seen = v.contentView.bounds, size = v.documentView?.frame.size ?? .zero
                let middle = size.width > 0 && size.height > 0 ? JSON.array([.number(Double(seen.midX / size.width)), .number(Double(seen.midY / size.height))]) : .null
                // `zooming`: a zoom is still on its way (where it is going), null once it got there.
                return ["magnification": .number(Double(v.magnification)), "fit": .number(Double(v.zoom.fit)), "most": .number(Double(v.zoom.most)), "middle": middle,
                        "zooming": v.zooming.map { .number(Double($0)) } ?? .null]
            } ?? .null,
            // Whether the 「显示」 menu's zoom commands are on, as the menu shows them.
            "zoomMenu": .object(Dictionary(uniqueKeysWithValues: ["放大图片", "缩小图片", "显示整张图片"].map { title in
                let item = Snapshots.menuItem(L.text(String.LocalizationValue(title)))
                return (title, item.map { JSON($0.isEnabled) } ?? .null)
            })),
            // The buttons on screen that `click <label>` can click.
            "clickable": JSON.array(ClickProbe.buttons.keys.sorted().map { JSON($0) }),
            "largeImageOf": store.largeImage.map { key -> JSON in
                switch key.of {
                case .served(let url): ["served": JSON(url)]
                case .attachment(let id): ["attachment": JSON(id.uuidString)]
                case .file(let path): ["file": JSON(path)]
                }
            } ?? .null,
            "stewardScheduleOpen": JSON(store.stewardPanels.scheduleOpen), "stewardTest": store.stewardTest ?? .null,
            "notificationApps": .object(store.notificationApps),
            // Settings › 通用 › 时区 as read from the server, and the zone the app writes its own dates in.
            "timeZone": store.timeZone ?? .null, "timeZoneMatches": store.timeZonePick.open ? JSON.array(TimeZoneSearch.matches(store.timeZone?["zones"].array ?? [], store.timeZonePick.query.trimmingCharacters(in: .whitespaces)).map { $0["id"] }) : .null, "appZone": JSON(NSTimeZone.default.identifier),
            "sendKey": JSON(SendKeySetting.shared.value.rawValue),
            // Settings › 通用 › 开机时打开: what the switch says of Janus as a login item.
            "launchAtLogin": JSON(LaunchAtLogin.shared.state.rawValue),
            // Settings › 关于 › 更新: whether updates install themselves.
            "autoUpdate": JSON(Updater.shared.automatic),
            "updateChannel": JSON(Updater.shared.channel.rawValue),
            // Whether this app would update itself: never while a test drives it.
            "updateEnabled": JSON(Updater.shared.enabled),
            // Settings › 数字员工 as listed: each group's title and its employees, in order.
            // The digital employee being edited, whether its editor offers 招聘顾问 (a new one), and
            // what it shows of leading: whether it may and the line under the switch.
            "editingEmployee": store.editingEmployee.map { ["id": $0["id"], "offersRecruiter": JSON(store.offersRecruiter($0)),
                                                    "canLead": store.employeeEditorJudged?.judged["canLead"] ?? .null,
                                                    "leadNote": store.employeeEditorJudged?.judged["leadNote"] ?? .null,
                                                    // The effort levels the editor offers for its model, as the server lists them.
                                                    "efforts": JSON.array((store.agent($0["agent"].str)?["options"]["effortFor"][$0["model"].str]["options"].array ?? []).map { $0["value"] })] } ?? .null,
            // The editor's history popover as drawn: the versions listed, and the one opened with
            // what it changed (fields before and after, the instructions line by line).
            "employeeHistory": store.employeeHistory.shown
                ? ["versions": store.employeeHistory.list.value?["versions"] ?? .null,
                   "opened": store.employeeHistory.opened.map { _ in store.employeeHistory.revision.value ?? .null } ?? .null]
                : .null,
            // The new-chat page and the team editor list them the same way.
            "setupLimits": ["clones": JSON(store.maxClones), "leadClones": JSON(store.cloneLimit(lead: true)), "sharedContext": JSON(store.sharedContextLimit)],
            "employeeGroups": JSON.array(store.servedEmployeeGroups.map { g in
                ["group": g["group"], "title": g["title"], "employees": g["employees"]]
            }),
            // The proposal sheet as shown: whose chat, each employee (number, name, lead, whether
            // the name is taken), the groups they are listed under and which are ticked.
            "proposalSheet": store.proposalSheet.map { p in
                ["chat": JSON(p.chat), "error": p.error.map(JSON.init) ?? .null, "agent": JSON(p.agent),
                 "picked": JSON.array(p.picked.sorted().map(JSON.init)), "focus": p.focus.map(JSON.init) ?? .null,
                 "edits": .object(p.edits.mapValues(\.json)),
                 "employees": JSON.array(p.employees.map { proposed -> JSON in ["n": JSON(proposed.n), "name": JSON(proposed.name), "lead": JSON(proposed.lead), "existing": JSON(proposed.existing),
                                                                 "change": proposed.change.map { JSON($0.summary) } ?? .null] }),
                 "groups": JSON.array(p.proposal.groups.map { g -> JSON in ["title": JSON(g.title), "employees": JSON.array(g.employees.map(JSON.init))] })]
            } ?? .null,
            // The digital employees whose own picture the app has loaded, with its size in pixels.
            "avatars": .object(AvatarImages.shared.images.mapValues { img in
                JSON(img.representations.first.map { $0.pixelsWide } ?? 0)
            }),
            // The memory popover where it is open: whether its window is on screen, the link that
            // filters it, and the memories it lists, each with what its row shows.
            "memoryPanel": store.memoryPanel.map { p -> JSON in
                let memories = store.memoryList(of: p.team)
                let attention = memories.filter(MemoryText.needsAttention).count
                return ["team": JSON(p.team), "onlyAttention": JSON(p.onlyAttention),
                        "shown": JSON(NSApp.windows.contains { $0.isVisible && String(describing: type(of: $0)).contains("Popover") }),
                        "filter": attention > 0 ? JSON(MemoryPanel.filterLabel(attention: attention, onlyAttention: p.onlyAttention)) : .null,
                        "listed": JSON.array(MemoryPanel.listed(memories, onlyAttention: p.onlyAttention).map {
                            ["id": $0["id"], "usage": $0["usage"], "attention": JSON(MemoryText.needsAttention($0) ? $0["attentionLabel"].str : ""),
                             "attentionTone": JSON(MemoryText.attentionTone($0).rawValue)]
                        })]
            } ?? .null,
            // Each team memory as its page shows it: the memories (kind, title, the
            // line under them, the lines beside them, how often found and why one needs a look), the memories a consolidation took out, and
            // the consolidation, by team.
            "memories": .object(store.memories.mapValues { m in
                ["memories": JSON.array(m["memories"].array.map {
                    ["id": $0["id"], "kind": $0["kindLabel"], "tone": JSON(MemoryText.tone($0).rawValue), "title": $0["title"], "hook": $0["hook"], "source": JSON(MemoryText.source($0)),
                     "facts": JSON.array(MemoryText.facts($0).map(JSON.init)), "usage": $0["usage"],
                     "attention": JSON(MemoryText.needsAttention($0) ? $0["attentionLabel"].str : ""),
                     "attentionTone": JSON(MemoryText.attentionTone($0).rawValue)]
                 }),
                 "takenOut": JSON.array(m["takenOut"].array.map { $0["id"] }),
                 "running": m["consolidation"]["running"], "last": m["consolidation"]["last"]["solo"],
                 // Whether 现在整理 shows, and the switch beside it: shown only for a Git repository.
                 "canStart": m["consolidation"]["canStart"], "repository": m["consolidation"]["repository"]]
            }),
            // What each consolidation page shown lists: the memories it changed (what it did,
            // whether still so), whether it can be undone and what undoing it did.
            "consolidationChanges": .object(store.consolidationChanges.mapValues { d in
                ["changes": JSON.array(d["changes"].array.map { ["id": $0["id"], "did": $0["did"], "tone": JSON(MemoryText.didTone($0).rawValue), "still": $0["still"]] }),
                 "canUndo": d["canUndo"], "undone": d["undone"]]
            }),
            "editingMemory": store.editingMemory?["id"] ?? .null,
            // Whether each team's consolidations read its repository's commits, as its switch shows.
            "readCommits": .object(Dictionary(uniqueKeysWithValues: store.teams.map { ($0.id, JSON($0.json["readCommits"].truthy)) })),
            // The run records each team page read, by team.
            "histories": .object(store.histories.mapValues { runRows($0.runs) }),
            // Each team's count in the sidebar (its goals' and its Loops' open items).
            "sidebar": .object(Dictionary(uniqueKeysWithValues: store.teams.map { team in
                (team.id, JSON(store.inbox.waiting(team: team.id)))
            })),
            // The open team page as shown: what waits on the person, one row per goal or
            // Loop, and the run records listed below it (those waiting are not listed again).
            "home": {
                guard case .home(let id) = store.screen, let w = store.team(id) else { return .null }
                let waiting = store.waiting(in: w)
                let hidden = Set(waiting.map(\.id))
                let knowledge = HomeView.knowledge(w, store: store)
                let rows: [JSON] = waiting.map { w -> JSON in
                    let loop: JSON = w.loop?["id"] ?? .null
                    return ["run": JSON(w.id), "loop": loop, "label": JSON(w.label), "items": JSON(w.entries.count)]
                }
                let history: [JSON] = store.histories[id]?.runs ?? []
                let records: [JSON] = history.filter { !hidden.contains($0["id"].str) }.map { $0["id"] }
                let loops: [JSON] = store.loops(of: id).map { $0["id"] }
                let focused = NSApp.windows.contains { $0.firstResponder is ComposerField.TextView && $0.isVisible && $0.canBecomeMain }
                var home: [String: JSON] = ["waiting": JSON.array(rows), "records": JSON.array(records)]
                // What the three tiles beside the name say, the Loops in the order of their
                // column, and whether the goal box has the keyboard.
                home["sharedContext"] = JSON(knowledge.sharedContext)
                home["memory"] = JSON(knowledge.memory)
                home["aboutYou"] = JSON(knowledge.aboutYou)
                home["loops"] = JSON.array(loops)
                home["goalFocused"] = JSON(focused)
                return .object(home)
            }(),
            // Each Agent card's runtime line as the settings page shows it
            // (docs/architecture/20261031-runtimes.md#api_shape): what the server says, the
            // state word the line derives, what its version menu holds, and — for a failed
            // install — exactly the two texts the popover shows (the server-worded reason and
            // Janus's own recent steps), so a test can check neither names the install tool.
            "runtimes": JSON.array(store.runtimes["runtimes"].array.map { a in
                ["id": a["id"], "current": a["current"], "versions": JSON.array(a["versions"].array.map { $0["version"] }),
                 "pinned": a["pinned"], "latest": a["latest"], "job": a["job"],
                 "state": JSON(RuntimeText.state(a, seen: store.autoUpdateSeen)?.rawValue ?? a["line"]["state"].str),
                 "menuShown": JSON(!a["line"]["menu"].array.isEmpty),
                 "menu": JSON.array(a["line"]["menu"].array.map { item -> JSON in
                     AppStore.RuntimeAction(rawValue: item["action"].str) == .use ? JSON("switch:\(item["version"].str)") : JSON("resume:\(a["latest"].str)")
                 }),
                 "reason": a["job"]["detail"], "recent": a["line"]["notes"]]
            }),
            // The library's MCP tab as shown: the code-mode switch, and each server's line on how
            // preparing it went and the tools it listed.
            "mcp": ["codeMode": JSON(store.codeMode),
                    "servers": JSON.array(store.libraryResources.filter { AppStore.LibraryKind.of($0) == .mcp }.map {
                        ["name": $0["name"], "warm": $0["warmStatus"]["text"], "toolsTitle": $0["toolsTitle"], "tools": JSON.array($0["tools"].array.map { $0["name"] })]
                    })],
            // The library's skill tab as shown: the sources' auto-update switch, the router
            // guide's catalog mode and order, the groups by where the skills came from, and each
            // skill's usage line and hints.
            "skills": [
                "autoUpdate": JSON(store.autoUpdateSources),
                "searched": JSON(Library.searched(store.library)),
                "groups": JSON.array(Library.skillGroups(store.library, skills: store.libraryResources.filter { AppStore.LibraryKind.of($0) == .skill }).map {
                    ["key": JSON(LibraryView.key($0.origin)), "items": JSON.array($0.items.map { $0["name"] })]
                }),
                "items": JSON.array(Library.catalogOrder(store.library, skills: store.libraryResources.filter { AppStore.LibraryKind.of($0) == .skill }).map {
                    ["name": $0["name"], "sessions": $0["uses"]["sessions"], "usage": JSON(Library.usage($0, now: L.nowMs())),
                     "hints": JSON.array($0["hints"].array.map { $0["kind"] }), "hintText": $0["hintTexts"],
                     "warning": $0["warning"]]
                }),
            ],
        ]
        if let r = store.run {
            let s = r.state
            // The proposals of digital employees drawn in the lead's conversation, as their
            // cards read: where each stands, who is on it and who was made from it.
            let proposals = JSON.array(SessionCard.rows(run: r, st: r.shown, info: r.shown.session(.member("lead")), target: .member("lead")).compactMap { row -> JSON? in
                guard case .item(let e, _) = row, case .proposal(let p)? = r.shown.lines[e.seq] else { return nil }
                return ["proposal": JSON(p.proposal), "title": JSON(p.title), "state": JSON(p.state.rawValue), "status": JSON(p.status),
                        "employees": JSON.array(p.employees.map { JSON($0.name) }), "created": JSON.array(p.created.map { JSON($0.name) }),
                        "changes": JSON.array(p.employees.filter(\.change).map { JSON($0.name) }), "updated": JSON.array(p.updated.map { JSON($0.name) })]
            })
            // The artifacts drawn in the lead's conversation, as their cards read.
            let artifacts = JSON.array(SessionCard.rows(run: r, st: r.shown, info: r.shown.session(.member("lead")), target: .member("lead")).compactMap { row -> JSON? in
                guard case .item(let e, _) = row, case .artifact(let a)? = r.shown.lines[e.seq] else { return nil }
                return ["artifact": JSON(a.artifact), "version": JSON(a.version), "title": JSON(a.title), "description": JSON(a.description),
                        "meta": JSON(a.meta), "newest": JSON(a.newest), "status": JSON(a.status)]
            })
            j["run"] = [
                "id": JSON(r.id), "loaded": JSON(r.loaded), "live": JSON(r.live), "readOnly": .bool(r.readOnly), "page": JSON(String(describing: r.page)),
                // What the run's menu and the workbench header offer, as the server allows at the shown position.
                "allowed": .object(r.shown.allowed.answers.mapValues { .bool($0["ok"].bool ?? false) }),
                // The cards waiting on the person, each with the answer its controls would send now,
                // the needs it still lacks, and whether it can be answered now (what keeps its
                // submit button off).
                "cards": JSON.array(r.state.cards.map { c in
                    let d = r.drafted(c)
                    return ["key": JSON(c.key), "kind": JSON(c.kind.rawValue), "title": JSON(c.title), "text": JSON(c.text),
                            "warning": JSON(c.warning), "answerable": .bool(c.answerable), "body": d?.body ?? .null,
                            "missing": JSON.array((d?.missing ?? []).map { JSON($0.title) })]
                }),
                // The approval above the composer that ⌘↩ and ⌘⌫ answer, with the labels of what they send.
                "dock": r.dock.map { d in
                    ["target": JSON(d.target.label), "key": JSON(d.key),
                     "primary": d.primary.map { JSON($0.label) } ?? .null, "deny": d.deny.map { JSON($0.label) } ?? .null] as JSON
                } ?? .null,
                "resumeNote": JSON(r.shown.resumeNote),
                // Why Janus paused the run, as the note above the card shows it.
                "pauseNote": r.shown.pauseNote.map { ["title": JSON($0.title), "fix": JSON($0.fix), "detail": JSON($0.detail),
                                                      "actions": JSON($0.actions.map(\.label))] as JSON } ?? .null,
                "tokenNote": JSON(r.shown.tokenNote),
                // How much of the run's whole log the app read: none until a page needs it.
                "log": r.log.map { JSON($0.count) } ?? .null,
                // The audit page's system rules, kept or not.
                "audit": JSON.array(r.state.audit.map { ["text": JSON($0.0), "ok": .bool($0.1), "note": JSON($0.2)] }),
                // The workbench header's status and the members' rows, as drawn.
                "capsule": JSON(r.shown.capsule.text), "capsuleTone": JSON(r.shown.capsule.tone.rawValue),
                "members": JSON.array(r.shown.members.map { ["id": JSON($0.id), "phase": JSON($0.phase.rawValue), "line": JSON($0.line), "stats": JSON($0.stats), "version": JSON($0.version)] }),
                // The team's posts as drawn in the lead's conversation (kind, by, subtask, text,
                // whether it waits on the person), each subtask's topic, who is at work, and the
                // composer's addressee (docs/architecture/20261206-macos_run_page.md#run_group).
                "posts": JSON.array(SessionCard.rows(run: r, st: r.shown, info: r.shown.session(.member("lead")), target: .member("lead")).compactMap { row -> JSON? in
                    guard case .post(_, let p, _, _) = row else { return nil }
                    return Self.post(p)
                }),
                "topics": .object(r.shown.feed.topics.mapValues { JSON.array($0.map(Self.post)) }),
                "mentions": JSON(r.shown.feed.mentions.count),
                "inspector": JSON(String(describing: r.inspector)),
                "sessionTab": r.sessionTab.map(JSON.init) ?? .null,
                "jump": r.jump.map { JSON($0.row) } ?? .null,
                "git": r.shown.page.git.map { g in .object(["from": JSON(g.from), "to": JSON(g.to),
                    "targets": .array(g.targets.map { .object(["label": JSON($0.label), "chosen": .bool($0.chosen)]) })]) } ?? .null,
                "goalNow": r.shown.run.goalNow.map(JSON.init) ?? .null,
                "goalOpen": JSON(r.goalOpen),
                "chat": JSON(r.isChat), "consolidation": JSON(r.isConsolidation),
                "proposals": proposals,
                "artifacts": artifacts,
                // The inspector's 交付物 under 文件.
                "deliverables": JSON.array(r.shown.page.delivered.map { JSON($0.path) }),
                "written": JSON.array(r.shown.page.written.map { JSON($0.path) }),
                // A consolidation's outcome as its page shows it.
                "consolidated": s.consolidated,
                // A Loop's page as shown: its Loop, the count in its header and the dispatched runs listed.
                "loop": r.isLoop ? {
                    let l = store.loop(ofRun: r.id) ?? .null
                    return ["id": l["id"], "title": l["title"], "phase": l["status"]["phase"], "state": l["state"],
                            "dispatchedCount": JSON(LoopText.dispatchedCount(l)),
                            "dispatched": JSON.array(r.loopDispatched.map { ["id": $0["id"], "key": $0["dispatchKey"], "status": $0["status"]] }),
                            // Where each wake starts and ends in its session, with the lines drawn there.
                            "marks": JSON.array(s.session(.member("lead")).evs.filter { [.loopWoke, .loopSlept].contains($0.type) }.map { e in
                                let text: String = switch s.lines[e.seq] {
                                case .divider(let t, _, _, _)?: t
                                case .note(let t, _)?: t
                                default: ""
                                }
                                return ["seq": JSON(e.seq), "type": JSON(e.type.rawValue), "text": JSON(text)]
                            })]
                }() : .null,
                // What each session's composer holds, by session (`subtask:T1`, `member:lead`).
                "drafts": .object(Dictionary(uniqueKeysWithValues: r.sessionDrafts.map { ($0.key.label, JSON($0.value)) })),
                "draftImages": .object(Dictionary(uniqueKeysWithValues: r.sessionImages.map { ($0.key.label, JSON($0.value.count)) })),
                // Each subtask's conversation and the lead's, as their cards lay them out: the rows in
                // turns at the display level chosen, what the composer suggests for its draft and the
                // live preview (docs/architecture/20261213-macos_session_card.md#session_turns).
                "conversations": .object(Dictionary(uniqueKeysWithValues: (s.orderedSubtasks.map { (SessionTarget.subtask($0.id), s.session(.subtask($0.id))) } + [(SessionTarget.member("lead"), s.session(.member("lead")))]).map { target, info in
                    let draft = r.sessionDrafts[target] ?? ""
                    let live = r.preview[target.label]
                    // What the server offered for this very draft (an answer for an earlier one is stale).
                    let offered = r.suggestions[target].flatMap { $0.draft == draft ? $0 : nil }
                    return (target.label, [
                        "rows": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).map { Self.row($0, run: r, st: s) }),
                        // The line under the conversation that the agent is at it (`WorkingLine`).
                        "working": JSON(info.working),
                        // What the header says of a running turn gone quiet (`QuietNote`), now.
                        "quiet": info.quiet?.line(at: L.nowMs()).map(JSON.init) ?? .null,
                        // The requests waiting above the composer, each with the row of the step it is about,
                        // and the tool calls that say they wait for the person's approval.
                        "requests": JSON.array(info.requests.map { ["key": JSON($0.key), "row": $0.row.map { JSON($0) } ?? .null] }),
                        "asking": JSON.array(info.evs.compactMap { e -> JSON? in
                            guard case .tool(let t)? = s.lines[e.seq], !t.asks.isEmpty else { return nil }
                            return ["seq": JSON(e.seq), "asks": JSON(t.asks)]
                        }),
                        "suggestions": JSON.array((offered?.rows ?? []).map { ["label": JSON($0.label), "group": $0.group.map(JSON.init) ?? .null, "from": $0.from.map(JSON.init) ?? .null] }),
                        "ghost": offered?.ghost.map(JSON.init) ?? .null,
                        "suggestNote": offered?.note.map(JSON.init) ?? .null,
                        "blocked": offered?.blocked.map(JSON.init) ?? .null,
                        // The Janus command whose panel is open over the composer, and what it shows.
                        "janus": r.janusPanel[target].map { JSON($0.rawValue) } ?? .null,
                        "resources": r.janusPanel[target].flatMap { c in r.sessionResources[target].map { $0[c.rawValue] } } ?? .null,
                        // The message Esc takes back, and the label under each message bubble shown.
                        "retract": info.retract.map { JSON($0.id) } ?? .null,
                        "bubbles": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .item(let e, _) = row, case .bubbles(let items)? = s.lines[e.seq] else { return [] }
                            return items.map { ["text": JSON($0.text), "via": JSON($0.via)] }
                        }),
                        // Janus's own one-line notes shown, as the server words and colours them.
                        "notes": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .item(let e, _) = row, case .note(let text, let tone)? = s.lines[e.seq] else { return [] }
                            return [["text": JSON(text), "tone": JSON(tone?.rawValue)]]
                        }),
                        // The calls and thoughts in the groups drawn, as their lines read.
                        "calls": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .activity(_, let es, _, _, _) = row else { return [] }
                            return es.compactMap { Self.call(s.lines[$0.seq]) }
                        }),
                        "preview": ["text": JSON(live?.text ?? ""), "tools": JSON(live?.tools.count ?? 0)],
                        // The context meter beside the session's controls, as drawn.
                        "meter": info.usage.map { JSON($0.meter) } ?? .null,
                        "meterTone": info.usage.map { JSON($0.tone.rawValue) } ?? .null,
                        // The controls under the composer as drawn: their labels, and whether
                        // they show and can be switched (`ControlsState`).
                        "controls": JSON.array(info.controls.map { JSON($0.label) }),
                        "controlsState": JSON(info.controlsState.rawValue),
                    ] as JSON)
                })),
                "status": JSON(s.run.status.rawValue), "paused": JSON(s.run.paused), "delivered": JSON(s.latestDelivery != nil),
                "goal": JSON(s.run.goal), "queueLabel": JSON(runLabel(r.runJSON).0),
                "accepted": JSON(s.latestDelivery?.accepted != nil), "events": JSON(r.replay ?? r.lastSeq),
                // The delivery under review as its card shows it (docs/architecture/20261206-macos_run_page.md#review).
                "review": s.latestDelivery.map { res -> JSON in
                    let d = Delivery(res)
                    let strings = { (xs: [String]) in JSON.array(xs.map { JSON($0) }) }
                    let stage = s.review?.stage
                    return ["stage": JSON(stage.map { String(describing: $0) }), "actions": .bool(r.offersReview(s.review)), "n": JSON(d.n),
                            "headline": JSON(d.headline), "decisions": strings(d.decisions), "merge": JSON(d.merge?.rawValue),
                            "mergeNote": JSON(d.mergeNote), "mergeWaits": .bool(s.review?.mergeWaits == true),
                            "accept": JSON(s.review?.accept.label ?? ""),
                            "changed": strings(d.changed),
                            "reports": JSON.array(s.page.reports.map { ["artifact": JSON($0.artifact), "version": JSON($0.version), "title": JSON($0.title)] }),
                            "reportOnly": JSON(s.page.reportOnly),
                            "requests": strings((s.review?.requests ?? []).map(\.text)),
                            "signals": JSON.array((s.review?.signals ?? []).map { ["source": JSON($0.source.rawValue), "text": JSON($0.text), "serious": .bool($0.serious)] }),
                            "subtasks": strings((s.delivery?.subtasks ?? []).map(\.subtask)), "facts": JSON(s.delivery?.facts ?? ""),
                            "rows": JSON.array((s.delivery?.subtasks ?? []).map { ["subtask": JSON($0.subtask), "metrics": JSON($0.metrics), "markers": strings($0.markers), "open": .bool($0.needsAttention), "strength": JSON($0.strength.text)] })]
                } ?? .null,
                // The check lines as the app holds them where they show: each event's (a result
                // card, the audit page, a subtask's trace), each subtask page's rows and its independent
                // verifications', and each delivery row's (docs/interfaces/20261206-http_api_run_views.md#run_view).
                "checkLines": [
                    "byEvent": .object(Dictionary(uniqueKeysWithValues: s.checks.map { (String($0.key), JSON.array($0.value.map(Self.check))) })),
                    "evidence": .object(s.evidence.mapValues { e in
                        ["rows": JSON.array(e.rows.map { Self.check($0.line) }),
                         "verifications": JSON.array(e.verifications.map { JSON.array($0.checks.map(Self.check)) })] as JSON
                    }),
                    "delivery": .object(Dictionary(uniqueKeysWithValues: (s.delivery?.subtasks ?? []).map { ($0.subtask, JSON.array($0.checks.map(Self.check))) })),
                ],
                "subtasks": JSON.array(s.orderedSubtasks.map { t in
                    ["id": JSON(t.id), "status": JSON(t.status.rawValue), "pill": JSON(t.pill.0), "member": JSON(t.member), "attempts": JSON(t.attempts.count),
                     "attemptLabel": JSON(t.attemptLabel),
                     "problem": t.attempts.last?.problem?.json ?? .null,
                     "verdict": JSON(t.verdict?.rawValue), "question": JSON(t.question?.question),
                     "traceGaps": JSON.array(t.traceGaps.map { JSON($0) }),
                     "traceNotes": JSON.array(t.traceNotes.map { JSON($0) }),
                     "git": JSON(s.session(.subtask(t.id)).git)]
                }),
                "inbox": JSON.array(s.inbox.map { ["kind": JSON($0.kind), "key": JSON($0.key), "subtask": JSON($0.subtask)] }),
                "tokens": r.usage.run.tokens.total.map { JSON($0) } ?? .null,
                // The collaborators' time as the usage section words it, and the numbers behind it.
                "subtaskTime": JSON(r.usage.words.rows.first { $0.label == L.text("子任务") }?.value),
                "subtaskMs": ["work": JSON(r.usage.time.workMs), "verify": JSON(r.usage.time.verifyMs), "rework": JSON(r.usage.time.reworkMs)],
                // The run card's wall-clock time right now, from the same displayed ledger and
                // live judgement as the view: the end-to-end test checks it advances by the
                // second without new events (docs/operations/20261213-e2e_scenarios.md#scenarios_runs).
                "elapsedMs": r.elapsedMs(at: L.nowMs()).map { JSON($0) } ?? .null,
                // Where the run works and where its accepted result went, as the delivery shows it.
                "worktree": JSON(s.run.repo.isEmpty ? nil : s.run.workdir), "branch": JSON(s.run.branch.isEmpty ? nil : s.run.branch), "merged": .bool(s.run.merged),
                // The blocks the last agent message is drawn as (`MarkdownText`).
                "lastReply": JSON.array(MD.blocks(s.events.last { $0.type == .memberMessage }?.data["text"].str ?? "").map { JSON(block($0)) }),
                "conversation": SessionProbe.json,
            ]
        }
        try? j.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name.isEmpty ? "state" : name).json"))
    }

    /// Whether the main window's composers all lie inside its content, as the window shows them;
    /// null when it has none.
    private static func composerInWindow() -> JSON {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }), let content = window.contentView else { return .null }
        func composers(_ v: NSView) -> [NSView] { (v is ComposerField.TextView ? [v] : []) + v.subviews.flatMap(composers) }
        let found = composers(content)
        if found.isEmpty { return .null }
        return JSON(found.allSatisfy { content.bounds.contains($0.convert($0.bounds, to: content)) })
    }

    /// A post as the end-to-end test compares it with the server's.
    static func post(_ p: Post) -> JSON {
        ["seq": JSON(p.seq), "kind": JSON(p.kind.rawValue), "by": JSON(p.by), "subtask": JSON(p.subtask), "title": JSON(p.title),
         "text": JSON(p.text), "you": .bool(p.you), "settled": JSON(p.settled)]
    }

    /// A check line as the end-to-end test compares it with the server's.
    static func check(_ c: CheckView) -> JSON {
        ["mark": JSON(c.mark.rawValue), "method": JSON(c.method.text), "help": JSON(c.method.help), "criterion": JSON(c.criterion),
         "evidence": JSON(c.evidence), "voice": JSON(c.voice)]
    }

    /// One conversation row as the test reads it: its kind, and what it shows in words.
    static func row(_ r: Served.Session.Row, run: RecordModel, st: Served.Record) -> JSON {
        switch r {
        case .section(let e, let injected, _): return ["kind": "section", "type": JSON(e.type.rawValue), "injected": JSON.array(injected.map { JSON($0.data["channel"].string ?? $0.type.rawValue) })]
        case .item(let e, _): return ["kind": "item", "type": JSON(e.type.rawValue), "seq": JSON(e.seq)]
        case .head(let id, let t, let open, _):
            return ["kind": "head", "id": JSON(id), "member": JSON(t.member), "open": open.map { JSON.bool($0) } ?? .null, "running": JSON(t.running), "stats": JSON(t.stats),
                    "summary": JSON(t.summary), "step": JSON(TurnHead.step(run, st, t))]
        case .activity(let id, let es, let open, _, _): return ["kind": "activity", "id": JSON(id), "calls": JSON(es.count), "open": open.map { JSON.bool($0) } ?? .null]
        case .text(let id, let es, let reply, let folded, _):
            return ["kind": reply ? "reply" : "text", "id": JSON(id), "text": JSON(es.map { $0.data["text"].str }.joined()), "folded": Self.folded(folded)]
        case .edits(_, let files, _): return ["kind": "edits", "files": JSON.array(files.map { ["path": JSON($0.path), "added": JSON($0.added), "removed": JSON($0.removed)] })]
        case .post(let id, let p, let folded, _): return ["kind": "post", "id": JSON(id), "post": post(p), "folded": Self.folded(folded)]
        }
    }

    /// A call or a thought in a group as its line reads: a call's verb, object, badge, icon, time
    /// and description; a thought's label.
    static func call(_ line: ServedLine?) -> JSON? {
        switch line {
        case .tool(let t)?:
            return ["verb": JSON(t.verb), "what": JSON(t.what), "badge": t.badge.map { JSON($0.text) } ?? .null, "icon": JSON(t.icon),
                    "about": JSON(t.about), "took": JSON(t.took), "files": JSON.array(t.open.map { JSON($0.name) })]
        case .thought(let label)?: return ["thought": JSON(label)]
        default: return nil
        }
    }

    /// How the summary shows a row in brief: its opening and whether it is open; null when whole.
    static func folded(_ f: Served.Session.Folded?) -> JSON {
        f.map { ["summary": JSON($0.text), "open": .bool($0.open)] } ?? .null
    }

    /// A block as the state names it: its kind, and for a table its header, for code its language.
    private static func block(_ n: MDDoc.Node) -> String {
        switch n {
        case .heading(let level, _): return "heading\(level)"
        case .para: return "para"
        case .list(let ordered, _, _): return ordered ? "ordered" : "list"
        case .code(let lang, _): return "code:" + lang
        case .quote: return "quote"
        case .table(let header, _, _): return "table:" + header.joined(separator: ",")
        case .rule: return "rule"
        case .image: return "image"
        }
    }
}

/// Where a conversation's rows are within its visible area (0 to `height`), for `state`
/// (`conversation`): a test checks
/// that rows do not overlap and that the newest one is in view. Measured only while a test drives
/// the app.
@MainActor
enum SessionProbe {
    static var rows: [Int: CGRect] = [:]
    static var visible: CGRect = .zero
    static var content: CGFloat = 0
    static var following = true
    /// Where the view was each time it moved or the content changed size, oldest first, with the
    /// time (ms), the content's height and whether it was following: a view that bounces while it
    /// follows a reply that only grows shows here as an offset that goes back up.
    static var trail: [(at: Double, offset: CGFloat, content: CGFloat, following: Bool)] = []

    /// Rows in the conversation's order (`order`; a row's id is its first event's sequence number,
    /// negative for a turn's own rows). Every row built reports where it is; rows taken out of the
    /// conversation's window drop out.
    static var json: JSON {
        let built = rows.sorted { (order[$0.key] ?? 0) < (order[$1.key] ?? 0) }
        let trail = JSON.array(trail.map { JSON.array([JSON(Int($0.at)), JSON(Int($0.offset.rounded())), JSON(Int($0.content.rounded())), .bool($0.following)]) })
        return ["following": .bool(following), "content": JSON(Int(content.rounded())), "trail": trail,
                "offset": JSON(Int(visible.minY.rounded())), "height": JSON(Int(visible.height.rounded())),
                "rows": JSON.array(built.map { ["id": JSON($0.key), "top": JSON(Int($0.value.minY.rounded())), "bottom": JSON(Int($0.value.maxY.rounded()))] })]
    }

    /// Each row's place in the conversation, top first.
    static var order: [Int: Int] = [:]

    struct Row: ViewModifier {
        let id: Int
        /// Its place in the conversation: ids are not in order (a turn's own rows have negative ones).
        let order: Int
        func body(content: Content) -> some View {
            if Snapshots.active {
                content
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .scrollView) } action: { SessionProbe.rows[id] = $0; SessionProbe.order[id] = order }
                    .onDisappear { SessionProbe.rows[id] = nil }
            } else {
                content
            }
        }
    }

    struct Scroll: ViewModifier {
        let following: Bool
        func body(content: Content) -> some View {
            if Snapshots.active {
                content
                    .onScrollGeometryChange(for: CGRect.self) { g in CGRect(x: 0, y: g.contentOffset.y, width: g.contentSize.height, height: g.visibleRect.height) } action: { _, r in
                        SessionProbe.visible = CGRect(x: 0, y: r.minY, width: 0, height: r.height)
                        SessionProbe.content = r.width
                        SessionProbe.trail.append((L.nowMs(), r.minY, r.width, SessionProbe.following))
                        if SessionProbe.trail.count > 600 { SessionProbe.trail.removeFirst(SessionProbe.trail.count - 600) }
                    }
                    .onChange(of: following, initial: true) { SessionProbe.following = following }
            } else {
                content
            }
        }
    }
}

/// Where the main window's sidebar and the page in its detail column are laid out, in the
/// window's coordinates, with the window's content size (`Snapshots.active` only): a page whose
/// minimum size became the window's laid both out taller than the window.
enum PageProbe {
    enum Part: String { case sidebar, page }
    static var frames: [Part: CGRect] = [:]

    static var json: JSON {
        func rect(_ r: CGRect?) -> JSON {
            guard let r else { return .null }
            return ["x": JSON(Int(r.minX.rounded())), "y": JSON(Int(r.minY.rounded())), "width": JSON(Int(r.width.rounded())), "height": JSON(Int(r.height.rounded()))]
        }
        let window = NSApp.windows.first { $0.isVisible && $0.canBecomeMain }?.contentView?.bounds
        return ["window": rect(window), "sidebar": rect(frames[.sidebar]), "page": rect(frames[.page])]
    }

    struct Probe: ViewModifier {
        let part: Part
        func body(content: Content) -> some View {
            if Snapshots.active {
                content.onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { PageProbe.frames[part] = $0 }
            } else {
                content
            }
        }
    }
}

/// The buttons a scenario clicks, by their accessibility label, for `click <label>` to run what a
/// click on one runs (`Snapshots.active` only). Not a synthesized mouse click: SwiftUI builds no
/// accessibility elements in its own process until an assistive app asks, and the test's windows,
/// out of the way and never key (`QuietWindows`), take a click as the one that brings them forward.
enum ClickProbe {
    /// The buttons on screen, by label and then by button: two buttons can share a label (a
    /// goal's picture in the run's header and in the lead's first line), and one leaving the screen
    /// takes only its own out. A lazy list keeps rows it scrolled out of view, so each says whether
    /// it is in view (one outside a scroll view always is).
    static var buttons: [String: [UUID: (inView: Bool, action: () -> Void)]] = [:]

    /// Marks button `id`, labelled `label`, that runs `action`.
    struct Mark: ViewModifier {
        let label: String
        let id: UUID
        let action: () -> Void
        func body(content: Content) -> some View {
            if Snapshots.active {
                content
                    .onAppear { ClickProbe.buttons[label, default: [:]][id] = (true, action) }
                    .onScrollVisibilityChange(threshold: 0.5) { ClickProbe.buttons[label]?[id]?.inView = $0 }
                    .onDisappear { ClickProbe.buttons[label]?[id] = nil; if ClickProbe.buttons[label]?.isEmpty == true { ClickProbe.buttons[label] = nil } }
            } else {
                content
            }
        }
    }

    /// Runs the button labelled `label`, the one in view when there are two, once there is one
    /// (up to two seconds).
    static func click(_ label: String) async {
        for _ in 0..<20 {
            if let all = buttons[label]?.values, let button = all.first(where: \.inView) ?? all.first { button.action(); return }
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
    }
}
