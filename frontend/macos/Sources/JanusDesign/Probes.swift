import SwiftUI

/// What a test driving the app learns from its views and cannot read from the store: where a
/// conversation's rows and the main window's parts are laid out, and the buttons on screen with what
/// a click on each runs. The app has none (`EnvironmentValues.probes` is nil) and its views add
/// nothing; the end-to-end driver puts its own in every window's environment.
@MainActor
package protocol Probes: AnyObject {
    /// Whether the views say where they are. Told at every step of a scroll, it takes longer than the step, so a test
    /// that measures how smooth the app is goes without.
    var places: Bool { get }
    /// Row `id` of the conversation, `order`-th in it, is at `frame` in its scroll view, measured
    /// from under the margin above the rows; nil once it left.
    func sessionRow(_ id: Int, order: Int, at frame: CGRect?)
    /// The conversation's scroll view shows `visible` (its offset and height) of `content` points,
    /// with a margin of `above` points over the rows.
    func sessionScrolled(visible: CGRect, content: CGFloat, above: CGFloat)
    /// Whether the conversation follows its newest row.
    func sessionFollowing(_ on: Bool)
    /// What the line at the end of the conversation says the running turn is at; nil without one.
    func sessionGoing(_ words: String?)
    /// Part `part` of the main window is at `frame`, in the window's coordinates.
    func page(_ part: PagePart, at frame: CGRect)
    /// The composer of session `session` is at `frame`, in the window's coordinates; nil once it left.
    func composer(_ session: String, at frame: CGRect?)
    /// Button `id`, labelled `label`, is on screen and runs `action`; nil once it left.
    func button(_ label: String, id: UUID, action: (() -> Void)?)
    /// Whether button `id` is in view in its scroll view.
    func button(_ label: String, id: UUID, inView: Bool)
}

/// The parts of the main window a test measures.
package enum PagePart: String {
    case sidebar, page
    /// The list of the projects in the sidebar.
    case list
}

private struct ProbesKey: EnvironmentKey {
    static let defaultValue: (any Probes)? = nil
}

extension EnvironmentValues {
    /// The driver's probes, when a test drives the app.
    package var probes: (any Probes)? {
        get { self[ProbesKey.self] }
        set { self[ProbesKey.self] = newValue }
    }
}

extension View {
    /// A conversation's row, measured for the driver.
    package func probedSessionRow(_ id: Int, order: Int) -> some View { modifier(ProbedSessionRow(id: id, order: order)) }

    /// A conversation's scroll view, measured for the driver.
    package func probedSessionScroll(following: Bool) -> some View { modifier(ProbedSessionScroll(following: following)) }

    /// The line at the end of a conversation that says what its running turn is at.
    package func probedSessionGoing(_ words: String) -> some View { modifier(ProbedSessionGoing(words: words)) }

    /// A part of the main window, measured for the driver.
    package func probedPage(_ part: PagePart) -> some View { modifier(ProbedPage(part: part)) }

    /// The composer of a session, measured for the driver.
    package func probedComposer(_ session: String) -> some View { modifier(ProbedComposer(session: session)) }

    /// A button the driver can click by its label (`click <label>`), running `action`; not there
    /// while it is disabled.
    package func probedButton(_ label: String, id: UUID, enabled: Bool = true, action: @escaping () -> Void) -> some View {
        modifier(ProbedButton(label: label, id: id, enabled: enabled, action: action))
    }
}

private struct ProbedSessionRow: ViewModifier {
    let id: Int
    /// Its place in the conversation: ids are not in order (a turn's own rows have negative ones).
    let order: Int
    @Environment(\.probes) private var probes

    func body(content: Content) -> some View {
        if let probes, probes.places {
            content
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .scrollView) } action: { probes.sessionRow(id, order: order, at: $0) }
                .onDisappear { probes.sessionRow(id, order: order, at: nil) }
        } else {
            content
        }
    }
}

private struct ProbedSessionScroll: ViewModifier {
    let following: Bool
    @Environment(\.probes) private var probes

    func body(content: Content) -> some View {
        if let probes, probes.places {
            content
                .onScrollGeometryChange(for: CGRect.self) { g in CGRect(x: g.contentInsets.top, y: g.contentOffset.y, width: g.contentSize.height, height: g.visibleRect.height) } action: { _, r in
                    probes.sessionScrolled(visible: CGRect(x: 0, y: r.minY, width: 0, height: r.height), content: r.width, above: r.minX)
                }
                .onChange(of: following, initial: true) { probes.sessionFollowing(following) }
        } else {
            content
        }
    }
}

private struct ProbedSessionGoing: ViewModifier {
    let words: String
    @Environment(\.probes) private var probes

    func body(content: Content) -> some View {
        if let probes {
            content
                .onChange(of: words, initial: true) { probes.sessionGoing(words) }
                .onDisappear { probes.sessionGoing(nil) }
        } else {
            content
        }
    }
}

private struct ProbedPage: ViewModifier {
    let part: PagePart
    @Environment(\.probes) private var probes

    func body(content: Content) -> some View {
        if let probes, probes.places {
            content.onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { probes.page(part, at: $0) }
        } else {
            content
        }
    }
}

private struct ProbedComposer: ViewModifier {
    let session: String
    @Environment(\.probes) private var probes

    func body(content: Content) -> some View {
        if let probes, probes.places {
            content
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { probes.composer(session, at: $0) }
                .onDisappear { probes.composer(session, at: nil) }
        } else {
            content
        }
    }
}

private struct ProbedButton: ViewModifier {
    let label: String
    let id: UUID
    let enabled: Bool
    let action: () -> Void
    @Environment(\.probes) private var probes
    /// What a click runs as the view stands now, not as it stood when the button was first shown.
    private final class Latest { var action: () -> Void = {} }
    @Local private var latest = Latest()

    func body(content: Content) -> some View {
        if let probes {
            let latest = latest, _ = latest.action = action, action = { latest.action() }
            content
                .onAppear { if enabled { probes.button(label, id: id, action: action) } }
                .onChange(of: enabled) { probes.button(label, id: id, action: enabled ? action : nil) }
                // Said in another language, it goes by its new label.
                .onChange(of: label) { old, _ in
                    probes.button(old, id: id, action: nil)
                    if enabled { probes.button(label, id: id, action: action) }
                }
                .modifier(InView(told: probes.places ? { probes.button(label, id: id, inView: $0) } : nil))
                .onDisappear { probes.button(label, id: id, action: nil) }
        } else {
            content
        }
    }
}

/// Whether a button is in view, for who asked.
private struct InView: ViewModifier {
    let told: ((Bool) -> Void)?

    func body(content: Content) -> some View {
        if let told { content.onScrollVisibilityChange(threshold: 0.5, told) } else { content }
    }
}
