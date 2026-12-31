import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusWire
import Testing

func expectedCopy(_ chinese: String, _ english: String) -> String {
    L.locale.identifier == "en" ? english : chinese
}

/// Dates and durations follow the app language while using the same time zone.
@Test func timesAreInTheAppsOwnWords() {
    var c = DateComponents(); c.year = 2026; c.month = 11; c.day = 12; c.hour = 20; c.minute = 16
    let cal = Calendar(identifier: .gregorian)
    let now = cal.date(from: c)!
    let ms = { (d: Date) in d.timeIntervalSince1970 * 1000 }
    let t = ms(now)
    let dates = [-60, -86400, 86400, -5 * 86400].map {
        L.dateTime(ms(now.addingTimeInterval(Double($0))), now: now)
    }
    let recent = [3000.0, 30_000, 600_000, 7_200_000].map { L.ago(t - $0, t) }
    let durations = [400.0, 5000, 125_000, 3_900_000].map(L.dur)
    if L.locale.identifier == "en" {
        #expect(dates == ["Today at 20:15", "Yesterday at 20:16", "Tomorrow at 20:16", "Nov 7, 20:16"])
        #expect(recent == ["Just now", "30 sec ago", "10 min ago", "2 hr ago"])
        #expect(durations == ["under 1 sec", "5 sec", "2 min 05 sec", "1 hr 5 min"])
    } else {
        #expect(dates == ["今天 20:15", "昨天 20:16", "明天 20:16", "11月7日 20:16"])
        #expect(recent == ["刚刚", "30 秒前", "10 分钟前", "2 小时前"])
        #expect(durations == ["不到 1 秒", "5 秒", "2 分 05 秒", "1 小时 5 分"])
    }
    #expect(L.dateTime(ms(now.addingTimeInterval(-400 * 86400)), now: now).contains("2025"))
}

/// A project's problems and an employee's reason it cannot run read as the server wrote them.
@Test func projectProblemsAndEmployeeReasonsReadAsServed() {
    let project = Project(["id": "w", "problems": [["text": "还没绑 Agent：文档", "action": "打开数字员工设置", "tab": "employees"]]])
    #expect(project.problems.map(\.text) == ["还没绑 Agent：文档"])
    #expect(project.problems.first?.tab == "employees")
    #expect(Employee(["id": "r", "unavailable": "还没有绑定 Agent"]).unavailable == "还没有绑定 Agent")
    #expect(Employee(["id": "r", "unavailable": .null]).unavailable == nil)
}

@Test func appLanguageSwitchesResourcesAndPersistsTheChoice() throws {
    let suite = "JanusTests.language." + UUID().uuidString
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    // The app's language for macOS, kept apart from the test runner's own.
    let appSuite = suite + ".app"
    let app = try #require(UserDefaults(suiteName: appSuite))
    defer { app.removePersistentDomain(forName: appSuite) }
    let settings = LanguageSettings(defaults: defaults, appDomain: app)
    #expect(settings.selection == .system && settings.atLaunch == .system)
    for (choice, label, pattern) in [(AppLanguage.english, "Settings", "MMM d, HH:mm"), (.chinese, "设置", "M月d日 HH:mm")] {
        settings.selection = choice
        let current = L.resources(for: settings.selection)
        #expect(L.text("设置", bundle: current.bundle) == label)
        #expect(current.day.dateFormat == pattern)
        #expect(LanguageSettings(defaults: defaults).selection == choice)
        // What macOS draws for Janus follows from the next launch.
        #expect(app.stringArray(forKey: "AppleLanguages") == [choice.rawValue])
        #expect(LanguageSettings(defaults: defaults).atLaunch == choice && settings.atLaunch == .system)
    }
    settings.selection = .system
    #expect(LanguageSettings(defaults: defaults).selection == .system)
    // Read the app's own layer: a missing value falls through to the system-wide one.
    #expect(app.persistentDomain(forName: appSuite)?["AppleLanguages"] == nil, "following the system leaves macOS to choose")
    // A choice kept before macOS knew it reaches macOS at the next launch.
    defaults.set("en", forKey: "janus.language")
    _ = LanguageSettings(defaults: defaults, appDomain: app)
    #expect(app.stringArray(forKey: "AppleLanguages") == ["en"])
}

@Test func bothLocalizationResourcesPreserveInterpolatedValues() {
    // The tables `L` reads (JanusBase's resources): each language's own `.lproj`.
    let en = L.resources(for: .english).bundle
    let zh = L.resources(for: .chinese).bundle
    #expect(en.bundleURL.lastPathComponent == "en.lproj" && zh.bundleURL.lastPathComponent == "zh-Hans.lproj")
    #expect(L.text("收件箱", bundle: en) == "Inbox")
    #expect(L.text("收件箱", bundle: zh) == "收件箱")
    let name = "实现者"
    #expect(L.text("还有必填项：\(name)", bundle: en) == "Required fields remaining: 实现者")
    #expect(L.text("还有必填项：\(name)", bundle: zh) == "还有必填项：实现者")
    let first = "/tmp/x", second = "codex", percent = 25
    #expect(L.text("在 \(first) 没有找到 \(second) 的配置。", bundle: en) == "Could not find settings for codex at /tmp/x.")
    #expect(L.text("上下文 \(percent)%", bundle: en) == "Context 25%")
    #expect(L.text("\(name) 第 \(2) 次交付", bundle: en) == "实现者, delivery 2")
    #expect(L.text("\(name) 第 \(2) 次交付", bundle: zh) == "实现者第 2 次交付")
}

/// A name is set in a Chinese sentence as the server sets it (`joined_zh`), whatever the code wrote around it: a
/// space against Latin letters and digits, none against Chinese. The English is as its table has it.
@Test func namesAreSpacedInAChineseSentence() {
    let en = L.resources(for: .english).bundle, zh = L.resources(for: .chinese).bundle
    let cases: [(String, String, String)] = [
        // (name, written with spaces, written without)
        ("账本", "在账本里新建", "账本归档了，随时能恢复"),
        ("ledger", "在 ledger 里新建", "ledger 归档了，随时能恢复"),
        ("研发A组", "在研发A组里新建", "研发A组归档了，随时能恢复"),
        ("前端 v2", "在前端 v2 里新建", "前端 v2 归档了，随时能恢复"),
        ("~/账本", "在 ~/账本 里新建", "~/账本归档了，随时能恢复"),
        ("", "在  里新建", "归档了，随时能恢复"),
    ]
    for (name, spaced, tight) in cases {
        #expect(L.text("在 \(name) 里新建", bundle: zh) == spaced)
        #expect(L.text("\(name)归档了，随时能恢复", bundle: zh) == tight)
    }
    #expect(L.text("在 \("账本") 里新建", bundle: en) == "New in 账本")
    // Two values set apart stay so; two side by side are set as one would write them.
    #expect(L.text("\("审阅") \("账本")", bundle: zh) == "审阅 账本" && L.text("\("给")\("Codex")", bundle: zh) == "给 Codex")
    #expect(L.text("\("项目主控")：\("做完了")", bundle: zh) == "项目主控：做完了")
    #expect(L.text("打开 \("「账本」") · \(3) 件", bundle: zh) == "打开 「账本」 · 3 件", "punctuation keeps what was written")
}

/// Patterns compiled once behave like the string methods they replace.
@Test func compiledPatternsMatchTheStringMethods() {
    #expect(L.tilde("/Users/someone/work/a.md") == "~/work/a.md" && L.tilde("/opt/a.md") == "/opt/a.md")
    #expect(MD.inline("看 `a.md` 和 **重点**").characters.count == "看 a.md 和 重点".count)
}
