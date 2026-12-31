import Foundation
import Observation
import os

package enum AppLanguage: String, CaseIterable {
    case system
    case chinese = "zh-Hans"
    case english = "en"

    package var title: String {
        switch self {
        case .system: L.text("跟随系统")
        case .chinese: "简体中文"
        case .english: "English"
        }
    }

    /// The app's own language as macOS keeps it (`AppleLanguages` in the app's domain, the one
    /// System Settings › Language & Region › Applications sets): what macOS draws for Janus (the
    /// open panel's buttons and sidebar, the standard menu items) follows it. None follows the system.
    var appleLanguages: [String]? { self == .system ? nil : [rawValue] }
}

/// SwiftUI observes the selection through L.text. Background event derivation reads it too.
/// A choice also becomes the app's language for macOS (`appDomain`), so the parts macOS draws
/// match from the next launch; macOS reads it only when an app starts.
@Observable package final class LanguageSettings {
    /// The end-to-end test's app keeps its settings apart and leaves the app's language alone.
    package static let shared = LanguageSettings(defaults: .janus, appDomain: UserDefaults.janus === UserDefaults.standard ? .standard : nil)
    private let defaults: UserDefaults
    private let appDomain: UserDefaults?
    private let stored: OSAllocatedUnfairLock<AppLanguage>
    /// The choice macOS started the app with: what it draws stays in that language until a relaunch.
    package let atLaunch: AppLanguage
    private static let key = "janus.language"

    init(defaults: UserDefaults, appDomain: UserDefaults? = nil) {
        self.defaults = defaults
        self.appDomain = appDomain
        atLaunch = defaults.string(forKey: Self.key).flatMap(AppLanguage.init(rawValue:)) ?? .system
        stored = OSAllocatedUnfairLock(initialState: atLaunch)
        // A choice made before Janus kept it for macOS too, or changed in System Settings since.
        if let codes = atLaunch.appleLanguages, appDomain?.stringArray(forKey: "AppleLanguages") != codes { appDomain?.set(codes, forKey: "AppleLanguages") }
    }

    package var selection: AppLanguage {
        get {
            access(keyPath: \.selection)
            return stored.withLock { $0 }
        }
        set {
            withMutation(keyPath: \.selection) {
                stored.withLock {
                    $0 = newValue
                    defaults.set(newValue.rawValue, forKey: Self.key)
                }
                if let codes = newValue.appleLanguages { appDomain?.set(codes, forKey: "AppleLanguages") } else { appDomain?.removeObject(forKey: "AppleLanguages") }
            }
        }
    }
}

extension L {
    private static let appBundle: Bundle? = Bundle.main.localizations.contains("zh-Hans") ? .main : nil
    private static let resources = appBundle ?? Bundle.module
    /// The language「跟随系统」means. Janus writes its own choice as the app's language for macOS, so
    /// the app's preferred localization is the system's only when the choice was to follow it;
    /// otherwise it is read from the system-wide languages.
    private static let systemLanguage = LanguageSettings.shared.atLaunch == .system
        ? appBundle?.preferredLocalizations.first ?? preferred(Locale.preferredLanguages)
        : preferred(UserDefaults.standard.persistentDomain(forName: UserDefaults.globalDomain)?["AppleLanguages"] as? [String] ?? Locale.preferredLanguages)

    private static func preferred(_ languages: [String]) -> String? {
        Bundle.preferredLocalizations(from: resources.localizations, forPreferences: languages + ["zh-Hans"]).first
    }

    struct LanguageResources {
        let bundle: Bundle
        let locale: Locale
        let clock, time, day, year, calendarDate: DateFormatter

        init(_ identifier: String) {
            let locale = Locale(identifier: identifier)
            let bundle = resources.url(forResource: identifier, withExtension: "lproj").flatMap(Bundle.init(url:)) ?? resources
            self.locale = locale
            self.bundle = bundle
            func formatter(_ pattern: String.LocalizationValue) -> DateFormatter {
                let formatter = DateFormatter()
                formatter.locale = locale
                formatter.dateFormat = String(localized: pattern, bundle: bundle)
                return formatter
            }
            clock = formatter("HH:mm:ss")
            time = formatter("HH:mm")
            day = formatter("M月d日 HH:mm")
            year = formatter("yyyy年M月d日 HH:mm")
            calendarDate = formatter("yyyy年M月d日")
        }
    }

    private static let english = LanguageResources("en")
    private static let chinese = LanguageResources("zh-Hans")

    static func resources(for selection: AppLanguage) -> LanguageResources {
        switch selection {
        case .english: english
        case .chinese: chinese
        case .system: systemLanguage == "en" ? english : chinese
        }
    }

    static var language: LanguageResources { resources(for: LanguageSettings.shared.selection) }
    package static var locale: Locale { language.locale }
    /// The app's language as the server names it (`lang`): what it writes the run views, the
    /// inbox and what it tells agents in.
    package static var serverLanguage: String { locale.identifier.hasPrefix("en") ? "en" : "zh" }

    package static func text(_ phrase: Phrase, bundle: Bundle = language.bundle) -> String {
        phrase.written(String(localized: phrase.value, bundle: bundle), chinese: bundle != english.bundle)
    }

    /// A word whose Chinese another concept shares but whose English it does not: looked up by
    /// `key`, `chinese` where the table has no entry for it.
    package static func text(key: StaticString, _ chinese: Phrase, bundle: Bundle = language.bundle) -> String {
        chinese.written(String(localized: key, defaultValue: chinese.value, bundle: bundle), chinese: bundle != english.bundle)
    }

    /// Janus-owned labels supplied by the service's Agent and resource catalogs, which are in
    /// Chinese: looked up in the same table, and shown as they are where it has no entry.
    package static func catalogText(_ value: String) -> String {
        language.bundle.localizedString(forKey: value, value: value, table: nil)
    }
}

extension L {
    /// Words with values in them, as `"…\(…)"` hands them over. Foundation looks them up as they are; each text
    /// among the values is marked where it starts and ends, so the Chinese is set around it as the server
    /// sets its own (`joined_zh` in `backend/crates/janus-base/src/text.rs`): a space where a name in Latin
    /// letters or digits meets a Chinese character, none between two Chinese ones, whatever the code wrote. A path
    /// keeps the space written beside it, which shows where it ends.
    package struct Phrase: ExpressibleByStringInterpolation {
        fileprivate let value: String.LocalizationValue
        private let marked: Bool

        package init(stringLiteral value: String) {
            self.value = String.LocalizationValue(stringLiteral: value)
            marked = false
        }

        package init(stringInterpolation parts: StringInterpolation) {
            value = String.LocalizationValue(stringInterpolation: parts.value)
            marked = parts.marked
        }

        package struct StringInterpolation: StringInterpolationProtocol {
            fileprivate var value: String.LocalizationValue.StringInterpolation
            fileprivate var marked = false

            package init(literalCapacity: Int, interpolationCount: Int) {
                value = .init(literalCapacity: literalCapacity, interpolationCount: interpolationCount)
            }

            package mutating func appendLiteral(_ literal: String) { value.appendLiteral(literal) }
            package mutating func appendInterpolation(_ number: some _FormatSpecifiable) { value.appendInterpolation(number) }
            package mutating func appendInterpolation(_ text: some StringProtocol) {
                value.appendInterpolation("\(Phrase.start)\(text)\(Phrase.end)")
                marked = true
            }
        }

        /// Around a text among the values; of the private use area, so in no text themselves.
        private static let start: Unicode.Scalar = "\u{F8D0}", end: Unicode.Scalar = "\u{F8D1}"

        /// `said`, which is this with its values in, without the marks; as `chinese`, spaced around them.
        fileprivate func written(_ said: String, chinese: Bool) -> String {
            guard marked else { return said }
            let han = { (c: Unicode.Scalar) in ("\u{4E00}" ... "\u{9FFF}").contains(c) }
            let latin = { (c: Unicode.Scalar) in c.isASCII && c.properties.isAlphabetic || ("0" ... "9").contains(c) }
            let apart = { (a: Unicode.Scalar, b: Unicode.Scalar) in han(a) && latin(b) || latin(a) && han(b) }
            let all = Array(said.unicodeScalars)
            var out = String.UnicodeScalarView()
            /// The end of the value before, while nothing came after it but one space: two values set apart stay so.
            var value: Unicode.Scalar?
            var path = false
            var i = 0
            while i < all.count {
                let c = all[i]
                let next = i + 1 < all.count ? all[i + 1] : nil
                switch c {
                case Self.start:
                    path = all[i...].prefix { $0 != Self.end }.contains { $0 == "/" || $0 == "\\" }
                    guard chinese, let next, next != Self.end, let last = out.last else { break }
                    if apart(last, next) {
                        out.append(" ")
                    } else if last == " ", !path, value == nil, han(next), let before = out.dropLast().last, han(before) {
                        out.removeLast()
                    }
                case Self.end:
                    guard all[i - 1] != Self.start else { break }
                    value = out.last
                    guard chinese, let last = out.last, let next, next != Self.start else { break }
                    if apart(last, next) {
                        out.append(" ")
                    } else if next == " ", !path, han(last), i + 2 < all.count, han(all[i + 2]) {
                        i += 1
                    }
                default:
                    if c != " " { value = nil }
                    out.append(c)
                }
                i += 1
            }
            return String(out)
        }
    }
}
