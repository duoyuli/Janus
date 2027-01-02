import JanusBase
import SwiftUI

/// A row of a settings page that goes somewhere, or unfolds what is under it (`open`), at a click
/// anywhere on it, with a quieter line on what is there, as `SettingsRow` has.
package struct OpenRow: View {
    let title: String
    let detail: String
    let open: Bool?
    let last: Bool
    let action: () -> Void
    @Local private var id = UUID()

    package init(_ title: String, _ detail: String, open: Bool? = nil, last: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.detail = detail
        self.open = open
        self.last = last
        self.action = action
    }

    package var body: some View {
        let button = Button(action: action) {
            HStack(spacing: 20) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(title)
                    Text(detail).font(.note).foregroundStyle(Color.faint)
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.right").font(.icon(.small, .semibold)).foregroundStyle(Color.faint)
                    .turns(90, when: open == true).frame(width: 12).accessibilityHidden(true)
            }
            .rowGround(line: !last)
            .rowButton()
        }
        .buttonStyle(.plain)
        .probedButton(title, id: id, action: action)
        if let open { button.accessibilityValue(open ? L.text("已展开") : L.text("已收起")) } else { button }
    }
}
