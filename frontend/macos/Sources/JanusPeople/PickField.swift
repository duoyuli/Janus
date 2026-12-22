import JanusBase
import JanusDesign
import SwiftUI

/// One of a list as a form's field: what is chosen, and the list to pick from under it.
package struct PickField<T: Hashable>: View {
    let label: String
    let items: [T]
    @Binding var selection: T
    let title: (T) -> String
    @Local private var open = false

    package init(_ label: String, _ items: [T], selection: Binding<T>, title: @escaping (T) -> String) {
        self.label = label
        self.items = items
        _selection = selection
        self.title = title
    }

    package var body: some View {
        Button(title(selection)) { open.toggle() }
        .buttonStyle(.fieldChoice)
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

/// A time of day as a form's fields (a Loop's, the daily brief's): the hour and the minute picked
/// apart, in Janus's time zone, and never a `Date`, so nothing converts it through this Mac's own
/// zone. Never typed: AppKit's time field took a pause between two digits as the end of the hour, so a slowly typed 18 became 08 (issue #3).
package struct TimeFields: View {
    @Binding var hour: Int
    @Binding var minute: Int
    package init(hour: Binding<Int>, minute: Binding<Int>) {
        _hour = hour
        _minute = minute
    }

    package var body: some View {
        HStack(spacing: 6) {
            PickField(L.text("时"), Array(0..<24), selection: $hour) { String(format: "%02d", $0) }
            Text(verbatim: ":").foregroundStyle(Color.dim)
            PickField(L.text("分"), Self.minutes(keeping: minute), selection: $minute) { String(format: "%02d", $0) }
        }
    }

    /// The minutes offered: every five, and the one already chosen.
    package static func minutes(keeping minute: Int) -> [Int] {
        Set(stride(from: 0, to: 60, by: 5)).union([minute]).sorted()
    }
}
