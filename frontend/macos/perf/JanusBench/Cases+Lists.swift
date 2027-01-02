import SwiftUI

@MainActor let listsCases = [
    // The least a list costs: rows with nothing in them.
    Case(name: "list.floor", of: "rows", sizes: [1000, 4000]) { n in
        Stage(ScrollView { LazyVStack(spacing: 0) { ForEach(0..<n, id: \.self) { _ in Color.clear.frame(height: 20) } } }).scrolling()
    },
]
