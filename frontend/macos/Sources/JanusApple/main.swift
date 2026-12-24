import AppKit
import CoreServices
import EventKit
import Foundation
import ScriptingBridge

// janus-apple: the steward's reader of Calendar, Reminders and Notes on this Mac. Janus's server
// runs it from Janus.app, so macOS asks the person on Janus's behalf and with Janus's words
// (Info.plist). It reads only once macOS allowed it, through Apple's own interfaces (EventKit for
// Calendar and Reminders, Apple Events to Notes), never their files, and it changes nothing.
// Calendar and Reminders do not go by Apple Events too: those do not expand repeating events, are
// slow for reminders, and macOS would ask to "control" the app.
//
//   janus-apple <calendar|reminders|notes> allow     ask macOS (it asks the person once)
//   janus-apple calendar read <from-ms> <to-ms>      events between the two
//   janus-apple reminders read <done-since-ms>       open reminders, and those done since
//   janus-apple notes read <since-ms> <most>         notes changed since, the newest <most>
//
// It answers one JSON object on stdout. Exit 0: done; 3: macOS has not allowed it
// (`{"denied": true}`); 1: anything else (`{"error": "…"}`).

/// How much of a text it hands over: the server keeps less.
let textMost = 4000
let notesApp = "com.apple.Notes"
/// What Notes calls its folder of deleted notes, in the languages it shows: never read.
let deletedFolders: Set<String> = ["Recently Deleted", "最近删除", "最近刪除"]

func answer(_ object: [String: Any], code: Int32 = 0) -> Never {
    let data = (try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])) ?? Data("{}".utf8)
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write(Data("\n".utf8))
    exit(code)
}

func fail(_ message: String) -> Never { answer(["error": message], code: 1) }
func denied() -> Never { answer(["denied": true], code: 3) }

func ms(_ d: Date?) -> Any { d.map { Int64(($0.timeIntervalSince1970 * 1000).rounded()) } ?? NSNull() }
func date(_ s: String) -> Date? { Int64(s).map { Date(timeIntervalSince1970: Double($0) / 1000) } }
func clip(_ s: String?) -> String { String((s ?? "").prefix(textMost)) }

// MARK: Calendar and Reminders

func allowed(_ kind: EKEntityType) -> Bool { EKEventStore.authorizationStatus(for: kind) == .fullAccess }

func events(_ store: EKEventStore, from: Date, to: Date) -> [[String: Any]] {
    store.events(matching: store.predicateForEvents(withStart: from, end: to, calendars: nil)).map { e in
        let me = e.attendees?.first { $0.isCurrentUser }
        let kind = e.calendar?.type
        return [
            "id": e.eventIdentifier ?? e.calendarItemIdentifier,
            "title": e.title ?? "",
            "start": ms(e.startDate),
            "end": ms(e.endDate),
            "allDay": e.isAllDay,
            "location": e.location ?? "",
            "notes": clip(e.notes),
            "calendar": e.calendar?.title ?? "",
            "subscribed": kind == .subscription || kind == .birthday,
            "declined": me?.participantStatus == .declined,
            "attendees": e.attendees?.count ?? 0,
            "organizer": e.organizer?.name ?? "",
            "modified": ms(e.lastModifiedDate ?? e.creationDate),
        ]
    }
}

func reminders(_ store: EKEventStore, matching p: NSPredicate) async -> [[String: Any]] {
    await withCheckedContinuation { done in
        store.fetchReminders(matching: p) { found in
            done.resume(returning: (found ?? []).map { r in
                let due = r.dueDateComponents
                return [
                    "id": r.calendarItemIdentifier,
                    "title": r.title ?? "",
                    "notes": clip(r.notes),
                    "list": r.calendar?.title ?? "",
                    "due": ms(due.flatMap { Calendar.current.date(from: $0) }),
                    "dueHasTime": due?.hour != nil,
                    "completed": r.isCompleted,
                    "completedAt": ms(r.completionDate),
                    "priority": r.priority,
                    "modified": ms(r.lastModifiedDate ?? r.creationDate),
                ]
            })
        }
    }
}

// MARK: Notes

/// Whether Janus may send Notes Apple Events; with `ask`, macOS asks the person when it has not yet.
/// Notes must be running for macOS to say.
func notesPermission(ask: Bool) async -> OSStatus {
    let target = NSAppleEventDescriptor(bundleIdentifier: notesApp)
    return await Task.detached {
        AEDeterminePermissionToAutomateTarget(target.aeDesc, AEEventClass(typeWildCard), AEEventID(typeWildCard), ask)
    }.value
}

/// Open Notes hidden when it is not running, without bringing it forward.
func launchNotes() async {
    if !NSRunningApplication.runningApplications(withBundleIdentifier: notesApp).isEmpty { return }
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: notesApp) else { fail("这台 Mac 上没有「备忘录」") }
    let how = NSWorkspace.OpenConfiguration()
    how.activates = false
    how.hides = true
    how.addsToRecentItems = false
    do { _ = try await NSWorkspace.shared.openApplication(at: url, configuration: how) } catch { fail("「备忘录」打不开：\(error.localizedDescription)") }
}

func notes(since: Date, most: Int) -> [[String: Any]] {
    guard let app = SBApplication(bundleIdentifier: notesApp),
          let all = app.value(forKey: "notes") as? SBElementArray else { fail("「备忘录」没有回应") }
    // One Apple Event per property for every note; the text only for the newest changed.
    let ids = all.value(forKey: "id") as? [String] ?? []
    let names = all.value(forKey: "name") as? [String] ?? []
    let changed = all.value(forKey: "modificationDate") as? [Date] ?? []
    let locked = all.value(forKey: "passwordProtected") as? [Bool] ?? []
    guard ids.count == names.count, ids.count == changed.count, ids.count == locked.count else { fail("「备忘录」的回答对不上") }
    let fresh = ids.indices.filter { changed[$0] >= since && !locked[$0] }.sorted { changed[$0] > changed[$1] }
    var out: [[String: Any]] = []
    for i in fresh {
        if out.count >= most { break }
        guard let note = all.object(withID: ids[i]) as? SBObject else { continue }
        let folder = (note.value(forKey: "container") as? SBObject)?.value(forKey: "name") as? String ?? ""
        if deletedFolders.contains(folder) { continue }
        out.append([
            "id": ids[i],
            "title": names[i],
            "folder": folder,
            "text": clip(note.value(forKey: "plaintext") as? String),
            "modified": ms(changed[i]),
        ])
    }
    return out
}

// MARK: Main

let args = Array(CommandLine.arguments.dropFirst())
guard args.count >= 2 else { fail("用法：janus-apple <calendar|reminders|notes> <allow|read> …") }
let store = EKEventStore()

switch (args[0], args[1]) {
case ("calendar", "allow"):
    let ok = (try? await store.requestFullAccessToEvents()) ?? false
    if ok { answer(["allowed": true]) } else { denied() }
case ("reminders", "allow"):
    let ok = (try? await store.requestFullAccessToReminders()) ?? false
    if ok { answer(["allowed": true]) } else { denied() }
case ("notes", "allow"):
    await launchNotes()
    switch await notesPermission(ask: true) {
    case noErr: answer(["allowed": true])
    case OSStatus(errAEEventNotPermitted), OSStatus(errAEEventWouldRequireUserConsent): denied()
    case let s: fail("macOS 没有回答能不能控制「备忘录」（\(s)）")
    }
case ("calendar", "read"):
    guard args.count == 4, let from = date(args[2]), let to = date(args[3]) else { fail("要给开始和结束的时刻") }
    guard allowed(.event) else { denied() }
    answer(["events": events(store, from: from, to: to)])
case ("reminders", "read"):
    guard args.count == 3, let since = date(args[2]) else { fail("要给完成时间的起点") }
    guard allowed(.reminder) else { denied() }
    let open = await reminders(store, matching: store.predicateForIncompleteReminders(withDueDateStarting: nil, ending: nil, calendars: nil))
    let done = await reminders(store, matching: store.predicateForCompletedReminders(withCompletionDateStarting: since, ending: Date(), calendars: nil))
    answer(["reminders": open + done])
case ("notes", "read"):
    guard args.count == 4, let since = date(args[2]), let most = Int(args[3]) else { fail("要给起点和最多几条") }
    await launchNotes()
    guard await notesPermission(ask: false) == noErr else { denied() }
    answer(["notes": notes(since: since, most: most)])
default:
    fail("不认识：\(args.joined(separator: " "))")
}
