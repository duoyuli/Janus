import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusSession
import JanusSettings
import JanusShell
import JanusSolos
import JanusState
import JanusSteward
import JanusWire
import SwiftUI

/// `state <name>`: what the app shows, written to `<name>.json` for the end-to-end test.
extension Snapshots {
    /// What the app shows, for checks that a picture cannot make: the inbox, the menu bar,
    /// the settings it loaded, and what it derived for the open run (the end-to-end test
    /// compares these with the server).
    func state(_ name: String, stores: AppStores, model: AppModel, dir: String) {
        let store = stores.root
        let steward = stores.steward
        let start = stores.start
        let side = stores.sidebar
        let loops = stores.loops
        let memory = stores.memory
        let library = stores.library
        let hostEnv = stores.hostEnv
        let agents = stores.agents
        let entries = { (xs: [InboxEntry]) in
            JSON.array(xs.map { ["key": JSON($0.key), "run": JSON($0.run), "kind": JSON($0.kind?.rawValue), "title": JSON($0.title), "sub": JSON($0.sub),
                                 "at": JSON($0.at?.driverName), "canWait": JSON($0.canWait), "actions": JSON($0.actions.map(\.label))] })
        }
        let ids = { (xs: [JSON]) in JSON.array(xs.map { ["id": $0["id"], "phase": $0["phase"], "pill": $0["pill"], "status": $0["status"]] }) }
        // Records as the sidebar draws them: under the chat that dispatched them (`deeper`) none has the mark of a copy.
        func records(_ xs: [RecordRow], deeper: Bool = false) -> JSON {
            JSON.array(xs.map { ["under": $0.under.map { ["label": JSON($0.label), "more": JSON($0.more), "records": records($0.records, deeper: true)] } ?? .null,
                                 "id": JSON($0.id), "owner": JSON($0.owner.rawValue), "title": JSON($0.title), "label": JSON($0.label.0), "waiting": JSON($0.waiting),
                                 "time": JSON($0.time), "atWork": JSON($0.atWork), "inCopy": JSON(deeper ? 0 : $0.inCopy?.files ?? 0), "project": JSON($0.project), "origin": JSON($0.origin?.rawValue),
                                 "people": JSON.array($0.people.map { JSON($0.name) })] })
        }
        let groups = { (xs: [SidebarView.Group]) in
            JSON.array(xs.map { g in
                ["id": JSON(g.id), "name": JSON(g.name), "waiting": JSON(g.waiting), "working": JSON(g.working), "more": JSON(g.more), "records": records(g.records),
                 "loops": g.loops.map { ["count": JSON($0.count), "waiting": JSON($0.waiting), "line": JSON($0.line)] } ?? .null]
            })
        }
        notices.hear()
        var j: JSON = [
            "screen": JSON(store.screen?.driverName), "settings": JSON(store.showingSettings),
            "toast": JSON(notices.latest), "toasts": JSON(notices.all), "rightClicked": .array(rightClicked.map { JSON($0) }),
            // The last question the app asked before going on (`SystemEffects.ask`).
            "asked": effects.asked.map { ["title": JSON($0.messageText), "text": JSON($0.informativeText), "warnings": JSON.array(($0.accessoryView as? QuestionWarnings)?.warnings.map { JSON($0) } ?? []), "ok": JSON($0.buttons[0].title)] } ?? .null,
            // What went wrong, shown until closed (`AppStore.fail`).
            "problems": JSON.array(store.problems.map(\.json)), "sheetProblems": JSON.array(store.sheetProblems.map(\.json)),
            // 返回 and 前进: the pages each way, as the screen above is written.
            "history": ["back": JSON.array(store.backStack.map { JSON($0.driverName) }),
                        "forward": JSON.array(store.forwardStack.map { JSON($0.driverName) }), "canGoBack": JSON(store.canGoBack)],
            "settingsTab": JSON(store.settingsTab.rawValue),
            // Whether a task's timeline is folded to one line (`page timeline`).
            "timelineFolded": JSON(UserDefaults.janus.bool(forKey: "janus.timelineFolded")),
            // The demonstration over the window, if it shows (`tourState`).
            "tour": tourState(stores),
            // The form sheet open, by what it opens on (`AppSheet.id`), and the shared context in it.
            "sheet": store.sheet.map { JSON($0.id) } ?? .null,
            "whatsNew": store.whatsNew.map(whatsNew) ?? .null,
            "sharedContext": { if case .sharedContext(let d) = store.sheet { JSON(d.text) } else { .null } }(),
            // 本机环境 as the settings page shows it: tools found, others found, what is shared.
            "hostEnv": hostEnv.hostEnv.value.map { ["hidden": JSON.array(hostEnv.hostHidden.map(JSON.init)), "defaults": $0["defaults"], "janus": $0["janus"]] } ?? .null,
            "hostTry": hostEnv.hostTry ?? .null, "permissionsReview": JSON(model.permissions.reviewPresented),
            "pending": entries(store.inbox.pending), "later": entries(store.inbox.later),
            // The inbox's 「干活中」 group, by record id.
            "working": JSON.array(store.working.map { JSON($0.id) }),
            "dock": JSON(NSApp.activationPolicy() == .regular),
            // Windows with a sheet on them (`close-sheet` waits for none).
            "sheets": JSON(sheets),
            "windows": JSON(NSApp.windows.filter { $0.isVisible && $0.canBecomeMain }.count),
            // The icon in the menu bar: there, and with a place in it.
            "menuBar": JSON(menuBar.map { $0.isVisible && $0.button?.window?.isVisible == true } ?? false),
            // Whether every composer of the main window lies inside it (null without one): a part
            // that pushes the page past the window takes the composer out of view.
            "composerInWindow": composerInWindow(),
            // Where the main window lays out its sidebar and the page beside it (`PageProbe`): both
            // fill the window's height whatever the page shows.
            "mainLayout": probes.mainLayout,
            // The pages and files the app opened, oldest first: published ones, 「打开」, the logs.
            "opened": JSON.array(effects.opened.map { JSON($0.absoluteString) }),
            // The files and folders the app showed in Finder (「在 Finder 中显示」), oldest first.
            "revealed": JSON.array(effects.revealed.map { JSON($0.path) }),
            // The newest review window: its list as headed, whether it can be searched, and each
            // listed file with the lines it shows (null while its hunks are not read).
            "review": store.services.windows.reviews.last.map { r -> JSON in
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
            "agents": ids(store.agents), "employees": ids(store.employees.map(\.json)), 
            // The projects and the presets as the settings read gave them.
            "projects": JSON.array(store.projects.map { p in
                ["id": JSON(p.id), "name": JSON(p.name), "path": JSON(p.path), "who": p.agent.map { One.agent($0).json } ?? .null, "whoName": JSON(p.whoName), "sharedContext": JSON(p.sharedContext),
                 "aboutYou": JSON(p.aboutYou), "readCommits": JSON(p.readCommits), "problems": JSON.array(p.problems.map { JSON($0.text) })]
            }),
            "presets": JSON.array(store.presets.map { p in
                ["id": JSON(p.id), "name": JSON(p.name), "line": JSON(p.line), "crew": p.crew.json]
            }),
            // The sidebar: how the person keeps it, and what it lists.
            "sidebar": ["open": JSON(side.open), "grouping": JSON(side.grouping.rawValue), "folded": JSON.array(side.folded.sorted().map { JSON($0) }), "unfolded": JSON.array(side.unfolded.sorted().map { JSON($0) }),
                        "projects": groups(store.sidebar.projects), "leftovers": store.sidebar.leftovers.map { groups([$0])[0] } ?? .null, "leftoversOpen": JSON(side.leftoversOpen), "byState": groups(store.sidebar.byState),
                        "loose": records(store.sidebar.loose), "looseMore": JSON(store.sidebar.looseMore),
                        "cloning": JSON.array(store.sidebar.cloning.map { ["id": JSON($0.id), "name": JSON($0.name), "failed": JSON($0.failed), "line": JSON($0.line), "why": JSON($0.why)] }),
                        "kept": JSON.array(store.sidebar.kept.map { ["id": JSON($0.id), "line": JSON($0.line), "files": JSON.array($0.files.map { JSON($0) })] }),
                        // Where the projects' names are in the main window, as `click-at` counts, and the one being dragged with where it would land.
                        "heads": .object(side.heads.mapValues { r in
                            let list = probes.list
                            return ["x": .number(list.minX + r.midX), "y": .number(list.minY + r.midY)]
                        }),
                        "drag": side.drag.map { ["id": JSON($0.id), "gap": JSON($0.gap), "top": .number($0.top)] } ?? .null, "undo": JSON(side.undo?.undoActionName ?? ""),
                        // The groups asked to list everything, with what they read.
                        "whole": .object(Dictionary(uniqueKeysWithValues: side.whole.map { g, pager in
                            (sidebarGroup(g), records(pager.records))
                        }))],
            "claudeEnvironments": .object(Dictionary(uniqueKeysWithValues: store.agents.filter {
                store.envAuth($0["kind"].str, $0["auth"].str)
            }.map { ($0["id"].str, $0["envText"]) })),
            // The open agent editor's environment text, as the person sees it.
            "agentEditorEnv": agents.agentEditorEnv.map(JSON.init) ?? .null,
            // The run or chat whose title is being edited in place in a list (`RenameField`).
            "renaming": JSON(store.renaming?.id),
            // The start page as shown: where and who, what is written, what the server said of it (nothing until it is about what is picked now),
            // and why 「开始」 is off.
            "start": ["project": JSON(start.project?.id), "who": start.who?.json ?? .null, "whoName": JSON(start.current?.whoName), "team": start.team?.json ?? .null,
                      "text": JSON(start.text), "images": JSON.array(start.images.map { ["id": JSON($0.id.uuidString), "name": JSON($0.name)] }),
                      "controls": JSON.array((start.current?.controls ?? []).map { JSON($0.label) }), "place": JSON(start.current?.place?.line), "takesOthers": start.current.map { JSON($0.takesOthers) } ?? .null, "carry": JSON(start.carry),
                      "uncommitted": JSON(start.current?.uncommitted?.line), "warnings": JSON((start.current?.warnings ?? [])), "problems": JSON.array((start.current?.problems ?? []).map { JSON($0.text) }),
                      "quota": JSON.array((start.current?.quota ?? []).map { q in ["agent": JSON(q.agent), "instead": JSON(q.instead), "line": JSON(q.line), "swapped": JSON(start.current?.swap[q.agent])] }),
                      "hindrance": JSON(start.hindrance),
                      "suggestions": JSON.array((start.suggestions.flatMap { $0.fits(start.text, at: start.caret) ? $0.rows : nil } ?? []).map { ["label": JSON($0.label), "detail": JSON($0.detail)] })],
            // Every project's Loops as the app shows them: what each is doing and how it reads.
            "loops": JSON.array(loops.loops.map {
                ["id": $0["id"], "solo": $0["solo"], "project": $0["project"], "title": $0["title"], "phase": $0["status"]["phase"], "label": $0["pill"]["text"],
                 "wakes": $0["status"]["wakes"], "when": JSON(LoopText.when($0))]
            }),
            "loopsStopped": loops.stopped?.json ?? .null,
            // What the Loop on its project's page did, wake by wake (null while no page shows one).
            "loopLog": loops.log.map { ["loop": JSON($0.loop), "wakes": JSON.array($0.wakes)] } ?? .null,
            // The steward's page as the app last read it, and the tab shown.
            "steward": steward.view ?? .null, "stewardTab": JSON(store.stewardTab?.rawValue), "stewardPanelFull": .bool(store.stewardPanelFull),
            // The connect sheet: the step shown, the connection as the server last said, the
            // preview, what the person wants collected as typed, and why the last request was refused.
            "stewardConnect": steward.stewardConnect.map { c in
                ["preset": c.preset["preset"], "step": JSON(c.key), "ready": JSON(c.ready), "busy": JSON(c.busy), "want": JSON(c.want),
                 "flow": c.flow ?? .null, "preview": c.preview ?? .null, "error": store.sheetProblems.last?.json ?? .null]
            } ?? .null,
            "stewardChannel": JSON(steward.stewardPanels.channelTab), "stewardChannelsOpen": JSON.array(steward.stewardPanels.channelOpen.sorted().map { JSON($0) }),
            "stewardSkippedOpen": JSON.array(steward.stewardPanels.skippedOpen.sorted().map { JSON($0) }),
            "serviceLost": .bool(store.serviceLostAt != nil),
            // What the briefs page shows: `daily`, `add`, or the number of a routine or a proposal; and what the
            // routine wrote, as read.
            "stewardBriefPick": steward.stewardPanels.brief == .daily ? "daily" : steward.stewardPanels.brief == .add ? "add" : { if case .item(let n) = steward.stewardPanels.brief { JSON(n) } else { .null } }(),
            "stewardRoutineDrafts": steward.routineDrafts.value ?? .null,
            // The follow-ups picked to ignore or delete together, in the page's order; null while none are being picked.
            "stewardPicked": steward.stewardPanels.picking == nil ? .null : .array(steward.pickedFollowUps.map { $0["id"] }),
            "stewardSourcesOpen": JSON.array(steward.stewardPanels.sourcesOpen.sorted().map { JSON($0) }),
            "stewardKeptSessions": steward.keptSessions.value ?? .null,
            // The drafts as they go when sent, with what the person changed, and the plans open.
            "stewardDrafts": JSON.array((steward.view?["projects"]["drafts"].array ?? []).map { d in
                let to = steward.draftChoice(d)
                return ["id": d["id"], "goal": JSON(to.goal), "project": JSON(to.project), "who": to.who?.json ?? .null]
            }),
            "stewardPlans": JSON.array(steward.stewardPanels.plansOpen.sorted().map { JSON($0) }),
            // The form connecting the wiki to a Git repository: the address, and the lines of the last test.
            "stewardWikiRemote": steward.stewardWikiRemote.map { f in
                ["url": JSON(f.url), "testing": JSON(f.testing), "checks": JSON.array(f.checks)]
            } ?? .null,
            // The wiki page open (its name, and the page as the app last read it), and the
            // follow-up opened to send.
            "stewardWikiFolded": JSON.array(steward.wikiFolded.sorted().map { JSON($0) }),
            "stewardWikiName": steward.stewardWikiName.map { JSON($0) } ?? .null, "stewardWikiPage": steward.stewardWikiPage ?? .null,
            "stewardSend": steward.stewardSend.map { s in
                ["id": JSON(s.id), "goal": JSON(s.goal), "project": JSON(s.project), "who": s.who?.json ?? .null]
            } ?? .null,
            // The guide: whether it shows and was seen, the line it gives to copy, the app's language.
            "guide": ["shown": JSON(store.guideShown), "seen": JSON(store.guide.seen), "prompt": store.byAgent["prompt"], "language": JSON(L.serverLanguage)],
            // 「开始使用 Janus」 as the app has it, and where it shows: on the first page or in the sidebar.
            "getStarted": store.sidebar.getStarted.map { list in
                ["title": JSON(list.title), "count": JSON(list.count), "place": JSON(store.onFirstPage ? "page" : "sidebar"),
                 "steps": JSON.array(list.steps.map { ["id": JSON($0.id), "title": JSON($0.title), "note": JSON($0.note), "done": JSON($0.done), "next": JSON($0.next), "goes": JSON($0.go != nil)] })]
            } ?? .null,
            // 「让 Agent 来配置」: where its popover is open and the line it shows and copies.
            "agentSetup": ["open": agents.agentSetupOpen.map { JSON($0.rawValue) } ?? .null, "prompt": store.byAgent["prompt"]],
            // 反馈: whether its pane is open, what is written in it and the GitHub page it last opened.
            "feedback": ["open": JSON(store.showingSettings && store.settingsTab == .general && store.feedbackOpen), "text": JSON(store.feedbackText),
                         "link": store.feedbackLink.map { JSON($0.absoluteString) } ?? .null,
                         "clipboard": JSON(effects.copied)],
            "stewardDraft": JSON(steward.stewardDraft), "stewardImages": JSON.array(steward.stewardImages.map { ["id": JSON($0.id.uuidString), "name": JSON($0.name)] }),
            // What the conversation shows while the steward is at work: the line and how long so far.
            "stewardWorking": steward.view.flatMap { StewardConversation.workingLine($0, now: Date()) }.map { JSON($0) } ?? .null,
            // The picture shown large: how far it is zoomed, between the whole picture and the
            // closest, and where the middle of what shows is on it (0 to 1 across and up).
            "largeImage": ZoomScrollView.shown.map { v -> JSON in
                let seen = v.contentView.bounds, size = v.documentView?.frame.size ?? .zero
                let middle = size.width > 0 && size.height > 0 ? JSON.array([.number(Double(seen.midX / size.width)), .number(Double(seen.midY / size.height))]) : .null
                // `zooming`: a zoom is still on its way (where it is going), null once it got there.
                return ["magnification": .number(Double(v.magnification)), "fit": .number(Double(v.zoom.fit)), "most": .number(Double(v.zoom.most)), "middle": middle,
                        "zooming": v.zooming.map { .number(Double($0)) } ?? .null]
            } ?? .null,
            // Whether the 「显示」 menu's zoom commands are on, as the menu shows them. The menu
            // is not updated first: that breaks off a zoom still moving.
            "zoomMenu": .object(Dictionary(uniqueKeysWithValues: ["放大图片", "缩小图片", "显示整张图片"].map { title in
                let item = menuItem(L.catalogText(title))
                return (title, item.map { JSON($0.isEnabled) } ?? .null)
            })),
            // The buttons on screen that `click <label>` can click.
            "clickable": JSON.array(probes.clickable.map { JSON($0) }),
            "largeImageOf": store.largeImage.map { key -> JSON in
                switch key.of {
                case .served(let url): ["served": JSON(url)]
                case .attachment(let id): ["attachment": JSON(id.uuidString)]
                case .file(let path): ["file": JSON(path)]
                case .diagram(let source): ["diagram": JSON(source)]
                }
            } ?? .null,
            "stewardScheduleOpen": JSON(steward.stewardPanels.scheduleOpen), "stewardTest": steward.stewardTest ?? .null,
            "notificationApps": .object(steward.notificationApps),
            // Settings › 通用 › 时区 as read from the server, and the zone the app writes its own dates in.
            "timeZone": store.timeZone ?? .null, "timeZoneMatches": store.timeZonePick.open ? JSON.array(TimeZoneSearch.matches(store.timeZone?["zones"].array ?? [], store.timeZonePick.query.trimmingCharacters(in: .whitespaces)).map { $0["id"] }) : .null, "appZone": JSON(NSTimeZone.default.identifier),
            // An Artifact's links for other devices, as the panel under its card words them.
            "artifactLinks": store.artifactLinks.map { ["about": JSON($0.about), "list": JSON.array($0.list.map { ["network": JSON($0.network), "host": JSON($0.host), "url": JSON($0.url)] })] } ?? .null,
            "sendKey": JSON(model.services.sendKey.value.rawValue),
            // Settings › 通用 › 开机时打开: what the switch says of Janus as a login item.
            "launchAtLogin": JSON(model.services.launchAtLogin.state.rawValue),
            // Settings › 通用: whether updates install themselves.
            "autoUpdate": JSON(model.services.updater.automatic),
            "updateChannel": JSON(model.services.updater.channel.rawValue),
            // The update page as it stands, and the versions the app would have swapped in.
            "update": update(model.services.updater),
            // The digital employee on screen to edit: what is not saved yet, whether it offers
            // 招聘顾问 (a new one), and what it shows of leading: whether it may and the line under the switch.
            "employeeEdit": agents.employeeEdit.map { e in
                ["id": JSON(e.id), "draft": e.draft, "dirty": JSON(e.dirty), "offersRecruiter": JSON(store.offersRecruiter(e.draft)),
                 "canLead": e.judged["canLead"], "leadNote": e.judged["leadNote"], "similar": e.judged["similar"],
                 // The permission modes it offers, each with what is chosen, and the line under them.
                 "permissions": JSON.array(e.judged["permissions"].array.map { x in
                     ["name": x["name"], "value": x["value"], "options": JSON.array(x["options"].array.map { $0["name"] })]
                 }),
                 "permissionsHint": store.agent(e.draft["agent"].str)?["permissionsHint"]["text"] ?? .null,
                 // The effort levels the editor offers for its model, as the server lists them.
                 "efforts": JSON.array((store.agent(e.draft["agent"].str)?["options"]["effortFor"][e.draft["model"].str]["options"].array ?? []).map { $0["value"] })]
            } ?? .null,
            // Its history as drawn: the versions listed, and the one opened with
            // what it changed (fields before and after, the instructions line by line).
            "employeeHistory": agents.employeeHistory.shown
                ? ["versions": agents.employeeHistory.list.value?["versions"] ?? .null,
                   "opened": agents.employeeHistory.opened.map { _ in agents.employeeHistory.revision.value ?? .null } ?? .null]
                : .null,
            // What the recruiter suggests to tidy, as the page lists it.
            "tidy": agents.tidy,
            // What the server allows a team and a shared context.
            "setupLimits": ["clones": JSON(store.maxClones), "sharedContext": JSON(store.sharedContextLimit)],
            // Settings › 团队 as listed: each group's title and its employees, in order.
            "employeeGroups": JSON.array(store.servedEmployeeGroups.map { g in
                ["group": g["group"], "title": g["title"], "employees": g["employees"], "fixed": g["fixed"]]
            }),
            // The way straight into a chat with 项目主控, as the app read it (null without one).
            "projectHub": store.projectHub.map { ["employee": JSON($0.employee), "line": JSON($0.line), "talk": JSON($0.talk)] } ?? .null,
            // The proposal sheet as shown: whose chat, each employee (number, name, lead, whether
            // the name is taken), the groups they are listed under and which are ticked.
            "proposalSheet": store.proposalSheet.map { p in
                ["chat": JSON(p.chat), "agent": JSON(p.agent),
                 "picked": JSON.array(p.picked.sorted().map(JSON.init)), "focus": p.focus.map(JSON.init) ?? .null,
                 "edits": .object(p.edits.mapValues(\.json)),
                 "employees": JSON.array(p.employees.map { proposed -> JSON in ["n": JSON(proposed.n), "name": JSON(proposed.name), "lead": JSON(proposed.lead), "existing": JSON(proposed.existing),
                                                                 "change": proposed.change.map { JSON($0.summary) } ?? .null] }),
                 "groups": JSON.array(p.proposal.groups.map { g -> JSON in ["title": JSON(g.title), "employees": JSON.array(g.employees.map(JSON.init))] })]
            } ?? .null,
            // The digital employees whose own picture the app has loaded, with its size in pixels.
            "avatars": .object(model.services.avatars.images.mapValues { img in
                JSON(img.representations.first.map { $0.pixelsWide } ?? 0)
            }),
            // The memories the open project's memory page lists, filtered as the person left it.
            "memoryListed": {
                guard case .memory(let project) = store.screen else { return .null }
                return JSON.array(memory.filter.listed(memory.memoryList(of: project)).map { $0["id"] })
            }(),
            // Each project's memory as its page shows it: the memories (kind, title, the
            // line under them, the lines beside them, how often found and why one needs a look), the memories a consolidation took out, and
            // the consolidation, by project.
            "memories": .object(memory.memories.mapValues { m in
                ["memories": JSON.array(m["memories"].array.map {
                    ["id": $0["id"], "kind": $0["kindLabel"], "title": $0["title"], "hook": $0["hook"], "source": JSON(MemoryText.source($0)),
                     "facts": JSON.array(MemoryText.facts($0).map(JSON.init)), "usage": $0["usage"],
                     "attention": $0["attentionLabel"]]
                 }),
                 "takenOut": JSON.array(m["takenOut"].array.map { $0["id"] }),
                 "running": m["consolidation"]["running"], "last": m["consolidation"]["last"]["solo"],
                 // Whether 现在整理 shows, and the switch beside it: shown only for a Git repository.
                 "canStart": m["consolidation"]["canStart"], "repository": m["consolidation"]["repository"]]
            }),
            // What each consolidation page shown lists: the memories it changed (what it did,
            // whether still so), whether it can be undone and what undoing it did.
            "consolidationChanges": .object(memory.consolidationChanges.mapValues { d in
                ["changes": JSON.array(d["changes"].array.map { ["id": $0["id"], "did": $0["did"], "still": $0["still"]] }),
                 "canUndo": d["canUndo"], "undone": d["undone"]]
            }),
            "editingMemory": memory.editingMemory?["id"] ?? .null,
            // Each Agent card's runtime line as the settings page shows it: what the server says, the
            // state word the line derives, what its version menu holds, and — for a failed
            // install — exactly the two texts the popover shows (the server-worded reason and
            // Janus's own recent steps), so a test can check neither names the install tool.
            "runtimes": JSON.array(store.runtimes["runtimes"].array.map { a in
                ["id": a["id"], "current": a["current"], "versions": JSON.array(a["versions"].array.map { $0["version"] }),
                 "pinned": a["pinned"], "latest": a["latest"], "job": a["job"],
                 "state": JSON(RuntimeText.state(a, seen: agents.autoUpdateSeen)?.rawValue ?? a["line"]["state"].str),
                 "menuShown": JSON(!a["line"]["menu"].array.isEmpty),
                 "menu": JSON.array(a["line"]["menu"].array.map { item -> JSON in
                     switch AgentsStore.RuntimeAction(rawValue: item["action"].str) {
                     case .use: JSON("switch:\(item["version"].str)")
                     case .reinstall: JSON("reinstall:\(item["version"].str)")
                     case .install, nil: JSON("resume:\(a["latest"].str)")
                     }
                 }),
                 "reason": a["job"]["detail"], "recent": a["line"]["notes"]]
            }),
            // What each Agent that signs in to an account says of it: in its row its state, its note, the
            // page to sign in on and what its button starts; in its editor the line beside the button.
            "logins": JSON.array(store.agents.filter { $0["loginLine"].exists }.map { a in
                ["id": a["id"], "pill": a["pill"]["text"], "note": a["phaseNote"], "ended": a["loginNote"], "page": a["loginLink"],
                 "menu": a["loginLine"]["menu"], "line": a["loginLine"]["text"]]
            }),
            // What each Agent's row says is wrong with it: its check failed, or its sign-in expired since.
            "agentProblems": JSON.array(store.agents.filter { $0["problem"].truthy }.map { a in
                ["id": a["id"], "pill": a["pill"]["text"], "title": a["problem"]["title"]]
            }),
            // Each Agent's 「操作电脑」 line as its details show it; none for one that has no such line.
            "computerUse": JSON.array(store.agents.filter { $0["computerUse"].truthy }.map { a in
                let line = a["computerUse"]
                return ["id": a["id"], "text": line["text"], "note": line["note"], "retry": line["retry"],
                        "problem": line["problem"]["title"]]
            }),
            // Each Agent's 「额度」 as its details show it: the windows, then the note; none for one without a report.
            "quota": JSON.array(store.agents.filter { $0["quota"].truthy }.map { a in
                ["id": a["id"], "note": a["quota"]["note"],
                 "windows": JSON.array(a["quota"]["windows"].array.map { JSON([$0["name"].str, $0["used"].str, $0["resets"].str].joined(separator: " ")) })]
            }),
            // The library's MCP tab as shown: each server's line on how preparing it went and the
            // tools it listed.
            "mcp": ["servers": JSON.array(library.libraryResources.filter { AppStore.LibraryKind.of($0) == .mcp }.map {
                        ["name": $0["name"], "warm": $0["warmStatus"]["text"], "toolsTitle": $0["toolsTitle"], "tools": JSON.array($0["tools"].array.map { $0["name"] })]
                    })],
            // The library's skill tab as shown: the sources' auto-update switch, the router
            // guide's catalog mode and order, the groups by where the skills came from, and each
            // skill's usage line and hints.
            "skills": [
                "autoUpdate": JSON(library.autoUpdateSources),
                "searched": JSON(library.library?["skillRouter"]["catalog"].str == "search"),
                "groups": JSON.array(Library.skillGroups(library.library, skills: library.libraryResources.filter { AppStore.LibraryKind.of($0) == .skill }).map {
                    ["key": JSON(LibraryView.key($0.origin)), "items": JSON.array($0.items.map { $0["name"] })]
                }),
                "items": JSON.array(library.libraryResources.filter { AppStore.LibraryKind.of($0) == .skill }.map {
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
                "id": JSON(r.id), "loaded": JSON(r.loaded), "live": JSON(r.live), "readOnly": .bool(r.readOnly), "panel": r.panel.map { JSON(panelPart($0)) } ?? .null, "panelFull": .bool(r.panelFull),
                // How it stands as its row in a list says it: a queued run's page shows its place in the queue so.
                "label": JSON(runLabel(r.runJSON).0),
                // The window's title over the record's page.
                "title": JSON(r.state.page.title),
                // What the run's menu and the page's bar offer, as the server allows at the shown position.
                "allowed": .object(r.shown.allowed.answers.mapValues { .bool($0["ok"].bool ?? false) }),
                // The cards of an Agent out of quota, as they read.
                "quota": JSON.array(r.outOfQuota(r.state).map { ["key": JSON($0.key), "title": JSON($0.title), "line": JSON($0.line), "resets": JSON($0.resets), "goOn": JSON($0.goOn(on: $0.pick))] }),
                // The cards waiting on the person, each with the answer its controls would send now,
                // the needs it still lacks, and whether it can be answered now (what keeps its
                // submit button off).
                "cards": JSON.array(r.state.cards.map { c in
                    let d = r.drafted(c)
                    return ["of": JSON(c.of?.ref.id), "from": JSON(c.of?.ref.title), "by": JSON(c.of?.by?.name), "key": JSON(c.key), "kind": JSON(c.kind.rawValue), "title": JSON(c.title), "text": JSON(c.text),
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
                // The audit log's system rules, kept or not.
                "audit": JSON.array(r.state.audit.map { ["text": JSON($0.0), "ok": .bool($0.1), "note": JSON($0.2)] }),
                // The newest events the audit log lists under its filter: the kind the app takes each for,
                // and what its row says.
                "audited": JSON.array(r.audited.suffix(r.auditShown).map { ["type": JSON($0.type.rawValue), "raw": $0.raw["type"], "text": JSON($0.text)] }),
                // The bar's status and the members' rows, as drawn.
                "capsule": JSON(r.shown.capsule.text), "capsuleTone": JSON(r.shown.capsule.tone.rawValue),
                "members": JSON.array(r.shown.members.map { ["id": JSON($0.id), "phase": JSON($0.phase.rawValue), "line": JSON($0.line), "stats": JSON($0.stats), "version": JSON($0.version)] }),
                // The team's posts as drawn in the lead's conversation (kind, by, subtask, text,
                // whether it waits on the person), each subtask's topic, who is at work, and the
                // composer's addressee.
                "posts": JSON.array(SessionCard.rows(run: r, st: r.shown, info: r.shown.session(.member("lead")), target: .member("lead")).compactMap { row -> JSON? in
                    guard case .post(_, let p, _, _) = row else { return nil }
                    return post(p)
                }),
                "topics": .object(r.shown.feed.topics.mapValues { JSON.array($0.map(post)) }),
                "mentions": JSON(r.shown.feed.mentions.count),
                "jump": r.jump.map { JSON($0.row) } ?? .null,
                "git": r.shown.page.git.map { g in .object(["from": JSON(g.from), "to": JSON(g.to),
                    "targets": .array(g.targets.map { .object(["label": JSON($0.label), "chosen": .bool($0.chosen)]) })]) } ?? .null,
                "goalNow": r.shown.run.goalNow.map(JSON.init) ?? .null,
                "note": JSON(r.shown.page.note), "dispatched": dispatched(r.shown), "work": work(r), "subagent": subagent(r),
                // What a chat in a copy says over and in its composer, and its changes under their headings
                // while the panel shows them.
                "copy": r.shown.page.copy.map { ["note": JSON($0.note), "left": JSON($0.left?.text)] as JSON } ?? .null,
                "changes": JSON.array((r.isChat && r.panel == .changes ? r.reviewed(r.shown.page.diffs).flatMap { r.review($0).list.value?.ofCopy(searching: false) } ?? [] : []).map {
                    ["title": JSON($0.title), "files": JSON.array($0.files.map { JSON($0.path) })]
                }),
                "chat": JSON(r.isChat), "consolidation": JSON(r.isConsolidation),
                "proposals": proposals,
                "artifacts": artifacts,
                // What the panel's 产出 lists as delivered and as written.
                "deliverables": JSON.array(r.shown.page.delivered.map { JSON($0.path) }),
                "written": JSON.array(r.shown.page.written.map { JSON($0.path) }),
                // A consolidation's outcome as its page shows it.
                "consolidated": s.consolidated,
                // A Loop's page as shown: its Loop, and the lines drawn in its session.
                "loop": r.isLoop ? {
                    let l = loops.loop(ofRun: r.id) ?? .null
                    return ["id": l["id"], "title": l["title"], "phase": l["status"]["phase"], "state": l["state"],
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
                // live preview.
                "conversations": .object(Dictionary(uniqueKeysWithValues: (s.orderedSubtasks.map { (SessionTarget.subtask($0.id), s.session(.subtask($0.id))) } + [(SessionTarget.member("lead"), s.session(.member("lead")))]).map { target, info in
                    let draft = r.sessionDrafts[target] ?? ""
                    let live = r.preview[target.label]
                    // What the server offered for this very draft (an answer for an earlier one is stale).
                    let offered = r.suggestions[target].flatMap { $0.fits(draft, at: r.sessionCarets[target]) ? $0 : nil }
                    return (target.label, [
                        "rows": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).map { row($0, run: r, st: s) }),
                        // The line under the conversation that the agent is at it (`WorkingLine`).
                        "working": JSON(info.working),
                        // The agent's plan: whether its strip shows over the composer, and each step
                        // with what its mark says.
                        "plan": ["shown": JSON(info.planLeft),
                                 "steps": JSON.array(info.plan.map { ["text": JSON($0.content), "mark": JSON(PlanSteps.mark($0.status).label)] })],
                        // What a running turn gone quiet says of it, now.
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
                        // Where that panel and the composer are on the screen.
                        "panelLayout": r.janusPanel[target] == nil ? .null : probes.panelLayout(target.label),
                        // The messages that wait above the composer to be read.
                        // What runs in the background, over the composer, with the last lines each wrote.
                        "background": info.background.map { b in
                            ["title": JSON(b.title), "commands": JSON.array(b.commands.map {
                                ["id": JSON($0.id), "command": JSON($0.command), "canStop": JSON($0.canStop), "output": JSON(live?.background[$0.id] ?? "")]
                            })]
                        } ?? .null,
                        "pending": JSON.array(info.pending.map { ["text": JSON($0.text), "label": JSON($0.label), "images": JSON($0.images.count), "acts": JSON($0.acts.map(\.label))] }),
                        // When each finished reply was said, by its row, in the conversation's order.
                        "replies": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).compactMap { row in info.saidAt[row.id].map { ["row": JSON(row.id), "said": JSON($0)] } }),
                        // The message Esc takes back, and the label under each message bubble shown.
                        "retract": info.retract.map { JSON($0.id) } ?? .null,
                        "bubbles": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .item(let e, _) = row, case .bubbles(let items)? = s.lines[e.seq] else { return [] }
                            return items.map { ["text": JSON($0.text), "via": JSON($0.via), "by": JSON($0.by?.line)] }
                        }),
                        // Janus's own one-line notes shown, as the server words and colours them.
                        "notes": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .item(let e, _) = row, case .note(let text, let tone)? = s.lines[e.seq] else { return [] }
                            return [["text": JSON(text), "tone": JSON(tone?.rawValue)]]
                        }),
                        // The agents it handed work to by itself, as the lines drawn for them read.
                        "subagents": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).compactMap { row -> JSON? in
                            guard case .item(let e, _) = row, case .subagent(let a)? = s.lines[e.seq] else { return nil }
                            return subagent(a, in: r)
                        }),
                        // The calls and thoughts in the groups drawn, as their lines read.
                        "calls": JSON.array(SessionCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                            guard case .activity(_, let es, _, _, _) = row else { return [] }
                            return es.compactMap { call(s.lines[$0.seq], of: $0, run: r) }
                        }),
                        // What was asked of the person, where it was asked.
                        "asked": JSON.array(info.evs.compactMap { if case .asked(let a)? = s.lines[$0.seq] { drawn(.asked(a)) } else { nil } }),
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
                "goal": JSON(s.run.goal),
                // The failure over the composer, as drawn.
                "problem": Notices.failure(r, s).map(\.json) ?? .null,
                "events": JSON(r.replay ?? r.lastSeq),
                // The delivery under review as its card shows it.
                "review": s.latestDelivery.map { res -> JSON in
                    let d = Delivery(res)
                    let strings = { (xs: [String]) in JSON.array(xs.map { JSON($0) }) }
                    let stage = s.review?.stage
                    return ["stage": JSON(stage.map { String(describing: $0) }), "full": .bool(s.review?.full == true), "n": JSON(d.n),
                            "headline": JSON(d.headline), "decisions": strings(s.cards.filter(s.deliveryAsks).map(\.title)), "merge": JSON(d.merge?.rawValue),
                            "mergeNote": JSON((s.review?.mergeNote ?? []).joined(separator: "\n")), "mergeWaits": .bool(s.review?.mergeWaits == true),
                            "asked": JSON(s.review?.asked ?? ""),
                            "changed": strings(d.changed),
                            "reports": JSON.array(s.page.reports.map { ["artifact": JSON($0.artifact), "version": JSON($0.version), "title": JSON($0.title)] }),
                            "files": JSON(s.page.changedFiles), "critiqueNote": JSON(s.review?.critiqueNote ?? ""),
                            "headings": strings([s.page.headings.result, s.page.headings.decisions]),
                            "unresolved": JSON(s.review?.unresolved ?? ""),
                            "issuesPage": s.page.issuesPage.map { ["artifact": JSON($0.artifact), "version": JSON($0.version), "title": JSON($0.title)] } ?? .null]
                } ?? .null,
                // The issues each subtask's page lists, as it words them.
                "issues": .object(s.page.subtasks.filter { !$0.value.issues.isEmpty }.mapValues { e in
                    JSON.array(e.issues.map { ["id": JSON($0.id), "text": JSON($0.text), "detail": JSON($0.detail), "pill": JSON($0.pill.0)] })
                }),
                "subtasks": JSON.array(s.orderedSubtasks.map { t in
                    ["id": JSON(t.id), "status": JSON(t.status.rawValue), "pill": JSON(t.pill.0), "member": JSON(t.member), "attempts": JSON(t.attempts.count),
                     "attemptLabel": JSON(t.attemptLabel),
                     "problem": t.attempts.last?.problem?.json ?? .null,
                     "question": JSON(t.question?.question),
                     "git": JSON(s.session(.subtask(t.id)).git)]
                }),
                "inbox": JSON.array(s.inbox.map { ["kind": JSON($0.kind), "key": JSON($0.key), "subtask": JSON($0.subtask)] }),
                "tokens": r.usage.run.tokens.total.map { JSON($0) } ?? .null,
                // The collaborators' time as the usage section words it, and the numbers behind it.
                "subtaskTime": JSON(r.usage.words.rows.first { $0.label == L.text("子任务") }?.value),
                "subtaskMs": ["work": JSON(r.usage.time.workMs), "critique": JSON(r.usage.time.critiqueMs), "rework": JSON(r.usage.time.reworkMs)],
                // The run's wall-clock time right now, from the same displayed ledger and
                // live judgement as the view: the end-to-end test checks it advances by the
                // second without new events.
                "elapsedMs": r.elapsedMs(at: L.nowMs()).map { JSON($0) } ?? .null,
                // Where the run works and where its result went, as the delivery shows it.
                "worktree": JSON(s.run.repo.isEmpty ? nil : s.run.workdir), "branch": JSON(s.run.branch.isEmpty ? nil : s.run.branch), "merged": .bool(s.run.merged),
                // The blocks the last agent message is drawn as (`MarkdownText`).
                "lastReply": JSON.array(MD.blocks(s.events.last { $0.type == .memberMessage }?.data["text"].str ?? "").map { JSON(block($0)) }),
                "conversation": probes.conversation,
            ]
        }
        try? j.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name.isEmpty ? "state" : name).json"))
    }

    /// Whether the main window's composers all lie inside its content, as the window shows them;
    /// null when it has none.
    private func composerInWindow() -> JSON {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }), let content = window.contentView else { return .null }
        func composers(_ v: NSView) -> [NSView] { (v is ComposerField.TextView ? [v] : []) + v.subviews.flatMap(composers) }
        let found = composers(content)
        if found.isEmpty { return .null }
        return JSON(found.allSatisfy { content.bounds.contains($0.convert($0.bounds, to: content)) })
    }

    /// A group of the sidebar as the `sidebar` command names it: a project's id, or `loose`.
    private func sidebarGroup(_ g: SidebarModel.Whole) -> String {
        switch g { case .project(let id): id; case .loose: "loose"; case .leftovers: "leftovers"; case .under(let id): "under:\(id)" }
    }

    /// The panel's part as the `page` command names it.
    func panelPart(_ p: RunPanel) -> String {
        switch p {
        case .subtask(let id): "subtask:\(id)"
        case .member(let id): "member:\(id)"
        case .changes: "changes"
        case .plan: "plan"
        case .files: "files"
        case .audit: "audit"
        case .work(let id): "work:\(id)"
        case .subagent(let id): "subagent:\(id)"
        }
    }

    /// What the open conversation handed out as its page shows it, on the cards and over the
    /// conversation; null when it never did.
    func dispatched(_ st: Served.Record) -> JSON {
        guard let work = st.page.dispatched else { return .null }
        return ["line": JSON(work.line), "waitingLine": JSON(work.waitingLine), "waiting": JSON(work.waiting), "items": JSON.array(work.items.map {
            ["id": JSON($0.id), "owner": JSON($0.ref.owner.rawValue), "title": JSON($0.ref.title), "who": JSON($0.who), "to": JSON($0.to), "place": JSON($0.place), "state": JSON($0.state.0), "detail": JSON($0.detail),
             "waiting": .bool($0.waiting), "canStop": .bool($0.canStop)]
        }), "cards": lines(st) { if case .dispatched(let id) = $0 { JSON(id) } else { nil } },
        "handedBack": lines(st) { if case .handedBack(let b) = $0 { ["id": JSON(b.id), "line": JSON(b.line), "text": JSON(b.text)] } else { nil } }]
    }

    /// The lines of the lead's conversation that `read` takes, in their order there.
    private func lines(_ st: Served.Record, _ read: (ServedLine) -> JSON?) -> JSON {
        JSON.array(st.session(.member("lead")).evs.compactMap { st.lines[$0.seq].flatMap(read) })
    }

    /// The piece of work the panel shows, as its own page would say it; null while it shows none.
    func work(_ r: RecordModel) -> JSON {
        guard let work = r.work else { return .null }
        let info = work.shown.session(.member("lead"))
        return ["id": JSON(work.id), "owner": JSON(work.owner.rawValue), "loaded": .bool(work.loaded), "panel": work.panel.map { JSON(panelPart($0)) } ?? .null,
                "placeholder": JSON(info.mode.placeholder), "draft": JSON(work.sessionDrafts[.member("lead")] ?? ""), "requests": JSON.array(info.requests.map { JSON($0.key) }),
                "said": JSON.array(info.evs.filter { $0.type == .memberMessage }.map { JSON($0.data["text"].str) })]
    }

    /// A subagent's line as drawn.
    func subagent(_ a: ServedSubagent, in r: RecordModel) -> JSON {
        ["id": JSON(a.id), "name": JSON(a.name), "state": JSON(a.state.rawValue), "doing": JSON(SubagentRow.doing(r, a)), "badge": JSON(a.badge?.text),
         "took": JSON(a.took), "said": JSON(a.said), "opens": .bool(a.opens)]
    }

    /// What one of the open conversation's subagents did, as the panel shows it; null while it shows none.
    func subagent(_ r: RecordModel) -> JSON {
        guard let page = r.subagent, let id = page.within?.id else { return .null }
        let st = page.shown, info = st.session(.member("lead"))
        let rows = SessionCard.rows(run: page, st: st, info: info, target: .member("lead"))
        return ["id": JSON(id), "loaded": .bool(page.loaded), "tabs": JSON.array(r.subagents.map { JSON($0.name) }), "rows": JSON.array(rows.map { row($0, run: page, st: st) }),
                "subagents": JSON.array(rows.compactMap { if case .item(let e, _) = $0, case .subagent(let a)? = st.lines[e.seq] { subagent(a, in: page) } else { nil } }),
                "asked": JSON.array(st.lines.sorted { $0.key < $1.key }.flatMap { _, l -> [JSON] in
                    guard case .bubbles(let all) = l else { return [] }
                    return all.map { JSON($0.text) }
                }),
                "said": JSON.array(info.evs.filter { $0.type == .memberMessage }.map { JSON($0.data["text"].str) })]
    }

    /// A post as the end-to-end test compares it with the server's.
    func post(_ p: Post) -> JSON {
        ["seq": JSON(p.seq), "kind": JSON(p.kind.rawValue), "by": JSON(p.by), "subtask": JSON(p.subtask), "title": JSON(p.title),
         "text": JSON(p.text), "brief": JSON(p.brief), "you": .bool(p.you), "drawn": drawn(p.drawn), "progress": JSON(p.progress)]
    }

    /// What a post is drawn as, in words: its line or its card's title, and who settled a question with what.
    private func drawn(_ d: Post.Drawn?) -> JSON {
        switch d {
        case .act(let a)?: ["act": JSON(a.line)]
        case .asked(let a)?: ["asked": JSON(a.line), "text": JSON(a.text), "code": JSON(a.code), "state": JSON(a.state.0), "answer": JSON(a.answer), "you": .bool(a.you)]
        case .submitted(let s)?: ["submitted": JSON(s.title), "text": JSON(s.text)]
        case .found(let f)?: ["found": JSON(f.title), "issues": JSON.array(f.issues.map { JSON($0.text) }), "still": JSON(f.still), "resolved": JSON(f.resolved)]
        case .brought(let b)?: ["merged": JSON(b.title), "undo": JSON(b.undo)]
        case nil: .null
        }
    }

    /// One conversation row as the test reads it: its kind, and what it shows in words.
    func row(_ r: Served.Session.Row, run: RecordModel, st: Served.Record) -> JSON {
        switch r {
        case .section(let e, let injected, _): return ["kind": "section", "type": JSON(e.type.rawValue), "injected": JSON.array(injected.map { JSON($0.data["channel"].string ?? $0.type.rawValue) })]
        case .item(let e, _):
            // What a line across the conversation says, with the smaller one below it.
            let across: JSON = if case .divider(let text, let sub, _, _)? = st.lines[e.seq] { JSON([text, sub].compactMap { $0 }.joined(separator: "\n")) } else { .null }
            return ["kind": "item", "type": JSON(e.type.rawValue), "seq": JSON(e.seq), "across": across]
        case .head(let id, let t, let open, _):
            return ["kind": "head", "id": JSON(id), "member": JSON(t.member), "open": open.map { JSON.bool($0) } ?? .null, "running": JSON(t.running), "stats": JSON(t.stats),
                    "summary": JSON(t.summary), "step": JSON(TurnHead.step(run, st, t)), "heading": JSON(t.heading)]
        case .activity(let id, let es, let open, _, _): return ["kind": "activity", "id": JSON(id), "calls": JSON(es.count), "open": open.map { JSON.bool($0) } ?? .null]
        case .older(_, let count, _, _): return ["kind": "older", "count": JSON(count)]
        case .text(let id, let es, let reply, let folded, _):
            return ["kind": reply ? "reply" : "text", "id": JSON(id), "text": JSON(es.map { $0.data["text"].str }.joined()), "folded": self.folded(folded)]
        case .edits(_, let files, _): return ["kind": "edits", "files": JSON.array(files.map { ["path": JSON($0.path), "added": JSON($0.added), "removed": JSON($0.removed)] })]
        case .post(let id, let p, let folded, _): return ["kind": "post", "id": JSON(id), "post": post(p), "folded": self.folded(folded)]
        }
    }

    /// A call or a thought in a group as its line reads: a call's verb, object, badge, icon, time
    /// and description, and the end of what its command wrote so far; a thought's label.
    func call(_ line: ServedLine?, of e: Event, run: RecordModel) -> JSON? {
        switch line {
        case .tool(let t)?:
            let tail = ToolRow.live(run, t, e)?.tail ?? t.tail
            return ["verb": JSON(t.verb), "what": JSON(t.what), "badge": t.badge.map { JSON($0.text) } ?? .null, "icon": JSON(t.icon),
                    "about": JSON(t.about), "took": JSON(t.took), "ran": JSON(tail?.command), "tail": JSON(tail?.text), "cut": JSON(tail?.cut), "files": JSON.array(t.open.map { JSON($0.name) })]
        case .thought(let label)?: return ["thought": JSON(label)]
        default: return nil
        }
    }

    /// How the summary shows a row in brief: its opening and whether it is open; null when whole.
    func folded(_ f: Served.Session.Folded?) -> JSON {
        f.map { ["summary": JSON($0.text), "open": .bool($0.open)] } ?? .null
    }

    /// A block as the state names it: its kind, and for a table its header, for code its language.
    private func block(_ n: MDDoc.Node) -> String {
        switch n {
        case .heading(let level, _): return "heading\(level)"
        case .para: return "para"
        case .list(let ordered, _, _): return ordered ? "ordered" : "list"
        case .code(let lang, _): return "code:" + lang
        case .diagram: return "diagram"
        case .quote: return "quote"
        case .table(let header, _, _): return "table:" + header.joined(separator: ",")
        case .rule: return "rule"
        case .image: return "image"
        }
    }
}

extension Screen {
    /// The page as `open` names it (`inbox`, `project:<id>`, `run:<id>`, `solo:<id>`), for `state`:
    /// the same whatever the app's module and types are called.
    var driverName: String {
        switch self {
        case .start(.anywhere): "start"
        case .start(.loose): "start:loose"
        case .start(.project(let id)): "start:\(id)"
        case .inbox: "inbox"
        case .steward: "steward"
        case .project(let id): "project:\(id)"
        case .loops(let id): "loops:\(id)"
        case .memory(let id): "memory:\(id)"
        case .run(let id): "run:\(id)"
        case .solo(let id): "solo:\(id)"
        }
    }
}

extension Snapshots {
    /// 「更新内容」 as shown: which version, and its changes by kind.
    private func whatsNew(_ w: WhatsNew) -> JSON {
        let shown = w.versions[w.shown], read = ReleaseNotes.grouped(ReleaseNotes.text(shown.notes, english: L.serverLanguage == "en"))
        return ["versions": JSON.array(w.versions.map { JSON($0.version) }), "shown": JSON(shown.version), "page": JSON(shown.page?.absoluteString),
                "text": JSON(read.text), "groups": JSON.array(read.groups.map { g in
                    ["kind": JSON(g.kind.title), "changes": JSON.array(g.changes.map { JSON($0) })]
                })]
    }

    /// The update as Settings › 通用 shows it: what it says and offers.
    private func update(_ updater: Updater) -> JSON {
        let status = updater.status
        return ["enabled": JSON(updater.enabled), "title": JSON(status.title), "note": JSON(status.note), "action": JSON(status.action?.label),
                "done": status.progress.map { JSON($0.done) } ?? .null, "total": status.progress.map { JSON($0.total) } ?? .null,
                "problem": status.problem?.json ?? .null, "current": JSON(updater.current), "latest": JSON(updater.latest?.version),
                "channelNote": JSON(updater.channelNote), "installed": JSON.array(effects.installed.map { JSON($0.path) })]
    }
}
