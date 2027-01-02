import JanusBase
import SwiftUI

extension View {
    /// A page's own surface on the window: rounded, with a hairline round it.
    package func pane() -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.pane)
        return background(Color.pane, in: shape).clipShape(shape).overlay(shape.strokeBorder(Color.line))
    }

    /// The ground of a composer or a delivery: a step up from the pane, with a line to be seen.
    package func box() -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.box)
        return background(Color.up, in: shape).overlay(shape.strokeBorder(Color.line2))
    }
}

/// The bar over a page: where it is (crumbs, its title) at the start, what can be done to it at the
/// end. With `menu`, that is a 「…」 there and the same menu on a right click anywhere on the bar.
package struct Bar<Lead: View, Trail: View, Items: View>: View {
    @ViewBuilder var lead: Lead
    @ViewBuilder var trail: Trail
    var menuLabel = ""
    var menu: Items?
    @Environment(\.sidebarToggle) private var sidebar
    package init(menuLabel: String = L.text("更多操作"), @ViewBuilder lead: () -> Lead, @ViewBuilder trail: () -> Trail, @ViewBuilder menu: () -> Items) {
        self.lead = lead()
        self.trail = trail()
        self.menuLabel = menuLabel
        self.menu = menu()
    }

    package var body: some View {
        if let menu {
            bar
                // Where nothing is on it, the bar still drags the window: a view with a menu of its own
                // keeps the presses on it from what is behind it.
                .background { Color.clear.contentShape(Rectangle()).gesture(WindowDragGesture()) }
                .contextMenu { menu }
        } else {
            bar
        }
    }

    private var bar: some View {
        HStack(spacing: 6) {
            if let sidebar {
                // The window's own buttons sit where the sidebar was.
                IconButton(symbol: "sidebar.left", label: L.text("打开侧栏"), action: sidebar).padding(.leading, 68)
            }
            lead
            Spacer(minLength: 12)
            trail
            if let menu { MoreMenu(label: menuLabel) { menu } }
        }
        .lineLimit(1)
        .padding(.leading, 8).padding(.trailing, 4)
        .frame(height: 34)
    }
}

extension Bar where Items == EmptyView {
    package init(@ViewBuilder lead: () -> Lead, @ViewBuilder trail: () -> Trail) {
        self.lead = lead()
        self.trail = trail()
    }
}

extension Bar where Trail == EmptyView, Items == EmptyView {
    package init(@ViewBuilder lead: () -> Lead) { self.init(lead: lead, trail: { EmptyView() }) }
}

extension Bar where Trail == EmptyView {
    package init(menuLabel: String, @ViewBuilder lead: () -> Lead, @ViewBuilder menu: () -> Items) {
        self.init(menuLabel: menuLabel, lead: lead, trail: { EmptyView() }, menu: menu)
    }
}

/// A step up from here in the bar: the project a session is in.
package struct Crumb: View {
    let title: String
    let action: () -> Void
    @Local private var over = false
    package init(_ title: String, action: @escaping () -> Void) {
        self.title = title
        self.action = action
    }

    package var body: some View {
        HStack(spacing: 6) {
            Button(action: action) { Text(title).foregroundStyle(over ? Color.ink : .dim).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .onPointer { over = $0 }
            Text(verbatim: "/").foregroundStyle(Color.faint).accessibilityHidden(true)
        }
        .fixedSize()
    }
}

private struct SidebarToggleKey: EnvironmentKey {
    static let defaultValue: (@MainActor () -> Void)? = nil
}

extension EnvironmentValues {
    /// Opens the sidebar; nil while it is open. A page's bar shows the button for it.
    package var sidebarToggle: (@MainActor () -> Void)? {
        get { self[SidebarToggleKey.self] }
        set { self[SidebarToggleKey.self] = newValue }
    }
}

/// Points on a grid, fading out toward the middle: the ground of the start page.
package struct DotGrid: View {
    package init() {}

    package var body: some View {
        Canvas { context, size in
            let step: CGFloat = 22
            var dots = Path()
            for x in stride(from: step / 2, to: size.width, by: step) {
                for y in stride(from: step / 2, to: size.height, by: step) {
                    dots.addEllipse(in: CGRect(x: x - 1, y: y - 1, width: 2, height: 2))
                }
            }
            context.fill(dots, with: .color(Color(light: "#35332e1f", dark: "#ffffff26")))
        }
        .overlay {
            GeometryReader { g in
                EllipticalGradient(stops: [.init(color: .pane, location: 0.55), .init(color: .pane.opacity(0), location: 1)],
                                   center: .init(x: 0.5, y: 0.42), startRadiusFraction: 0, endRadiusFraction: 0.75)
                    .frame(width: g.size.width, height: g.size.height)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// The title of a part of a page, how many things in it wait on the person, and its own actions at
/// the end.
package struct BlockTitle<Actions: View>: View {
    let title: String
    let waiting: Int
    @ViewBuilder var actions: Actions
    package init(_ title: String, waiting: Int = 0, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.waiting = waiting
        self.actions = actions()
    }

    package var body: some View {
        HStack(spacing: 8) {
            Text(title).font(.section).accessibilityAddTraits(.isHeader)
            if waiting > 0 { WaitingCount(n: waiting) }
            Spacer(minLength: 8)
            actions
        }
        .frame(minHeight: 26)
    }
}

extension BlockTitle where Actions == EmptyView {
    package init(_ title: String, waiting: Int = 0) { self.init(title, waiting: waiting, actions: { EmptyView() }) }
}

/// One row of a list, under a hairline: who or what at the start, the words, a quiet end. With an
/// `action` the whole row opens it. A `flush` one starts where its hairline does.
package struct Line<Lead: View, Content: View, Trail: View>: View {
    var flush = false
    var action: (() -> Void)?
    @ViewBuilder var lead: Lead
    @ViewBuilder var content: Content
    @ViewBuilder var trail: Trail
    package init(flush: Bool = false, action: (() -> Void)? = nil, @ViewBuilder lead: () -> Lead, @ViewBuilder content: () -> Content, @ViewBuilder trail: () -> Trail) {
        self.flush = flush
        self.action = action
        self.lead = lead()
        self.content = content()
        self.trail = trail()
    }

    package var body: some View {
        Group {
            if let action {
                Button(action: action) { row }.buttonStyle(.plain).hoverable(0)
            } else {
                row
            }
        }
        .padding(.horizontal, flush ? -8 : 0)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
    }

    private var row: some View {
        HStack(spacing: 12) {
            lead
            content.frame(maxWidth: .infinity, alignment: .leading)
            trail
        }
        .padding(.horizontal, 8).padding(.vertical, 10)
        .contentShape(Rectangle())
    }
}

extension Line where Trail == EmptyView {
    package init(action: (() -> Void)? = nil, @ViewBuilder lead: () -> Lead, @ViewBuilder content: () -> Content) {
        self.init(action: action, lead: lead, content: content, trail: { EmptyView() })
    }
}

extension Line where Lead == EmptyView {
    package init(action: (() -> Void)? = nil, @ViewBuilder content: () -> Content, @ViewBuilder trail: () -> Trail) {
        self.init(action: action, lead: { EmptyView() }, content: content, trail: trail)
    }
}

extension Line where Lead == EmptyView, Trail == EmptyView {
    package init(action: (() -> Void)? = nil, @ViewBuilder content: () -> Content) {
        self.init(action: action, lead: { EmptyView() }, content: content, trail: { EmptyView() })
    }
}

/// A row's words: what it is, and one quieter line on it under that.
package struct TwoLines: View {
    let title: String
    let detail: String
    var strong = false
    /// It stands in a row that is lit.
    var lit = false
    package init(_ title: String, _ detail: String, strong: Bool = false, lit: Bool = false) {
        self.title = title
        self.detail = detail
        self.strong = strong
        self.lit = lit
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title).font(strong ? .text.weight(.medium) : .text).fixedSize(horizontal: false, vertical: true)
            if !detail.isEmpty {
                Text(detail).font(.note).foregroundStyle(Color.faint(on: lit)).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A word that says what a thing is, on a quiet ground: 「负责人」, a kind of memory.
package struct Tag: View {
    let text: String
    /// Set when a click on it folds and opens what it counts: whether that is open.
    package let open: Bool?
    package init(_ text: String, open: Bool? = nil) {
        self.text = text
        self.open = open
    }

    package var body: some View {
        HStack(spacing: 3) {
            Text(text).lineLimit(1)
            if let open {
                Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).turns(-90, when: !open).accessibilityHidden(true)
            }
        }
        .font(.fine).foregroundStyle(Color.dim)
        .padding(.horizontal, 6).padding(.vertical, 1)
        .background(Color.up2, in: RoundedRectangle(cornerRadius: Radius.chip))
        .fixedSize()
    }
}

/// A page that scrolls inside its pane, its content no wider than it reads well.
package struct ScrollPage<Content: View>: View {
    var width: CGFloat = 1040
    @ViewBuilder var content: Content
    package init(width: CGFloat = 1040, @ViewBuilder content: () -> Content) {
        self.width = width
        self.content = content()
    }

    package var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .frame(maxWidth: width, alignment: .leading)
                .padding(.horizontal, 30).padding(.top, 26).padding(.bottom, 50)
                .frame(maxWidth: .infinity)
        }
        .fillsRoom()
        .pane()
    }
}
