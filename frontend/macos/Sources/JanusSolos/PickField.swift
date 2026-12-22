import JanusBase
import JanusDesign
import JanusPeople
import SwiftUI

/// One of a list as a form's field: what is chosen, and the list to pick from under it.
struct PickField<T: Hashable>: View {
    let label: String
    let items: [T]
    @Binding var selection: T
    let title: (T) -> String
    @Local private var open = false

    init(_ label: String, _ items: [T], selection: Binding<T>, title: @escaping (T) -> String) {
        self.label = label
        self.items = items
        _selection = selection
        self.title = title
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.field)
        Button { open.toggle() } label: {
            HStack(spacing: 8) {
                Text(title(selection))
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(Color.faint)
            }
            .padding(.horizontal, 11).frame(minHeight: 34)
            .background(Color.up, in: shape)
            .overlay(shape.strokeBorder(Color.line2))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .fixedSize()
        .accessibilityLabel(label)
        .accessibilityValue(title(selection))
        .picker(isPresented: $open, width: 160) {
            ForEach(items, id: \.self) { item in
                PickRow(title: title(item), on: item == selection) {
                    selection = item
                    open = false
                }
            }
        }
    }
}

/// A time of day as a form's fields, the hour and the minute picked apart. Never typed: AppKit's time
/// field took a pause between two digits as the end of the hour, so a slowly typed 18 became 08 (issue #3).
struct TimeFields: View {
    @Binding var hour: Int
    @Binding var minute: Int

    var body: some View {
        HStack(spacing: 6) {
            PickField(L.text("时"), Array(0..<24), selection: $hour) { String(format: "%02d", $0) }
            Text(verbatim: ":").foregroundStyle(Color.dim)
            PickField(L.text("分"), Self.minutes(keeping: minute), selection: $minute) { String(format: "%02d", $0) }
        }
    }

    /// The minutes offered: every five, and the one already chosen.
    static func minutes(keeping minute: Int) -> [Int] {
        Set(stride(from: 0, to: 60, by: 5)).union([minute]).sorted()
    }
}
