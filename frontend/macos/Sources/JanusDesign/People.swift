import AppKit
import JanusBase
import SwiftUI

/// Someone's face: a digital employee's own picture when they have one, else a small pattern in
/// their color, always the same for the same person; an Agent itself is its kind's mark on grey.
package struct Face: View {
    let person: Person
    let size: CGFloat
    /// A picture to show instead, such as one chosen in the editor and not saved yet.
    var picture: NSImage?
    @Environment(\.avatarImage) private var avatarImage

    package init(_ person: Person, size: CGFloat = 22, picture: NSImage? = nil) {
        self.person = person
        self.size = size
        self.picture = picture
    }

    package var body: some View {
        content
            .frame(width: size, height: size)
            .clipShape(RoundedRectangle(cornerRadius: Self.radius(size)))
            .accessibilityHidden(true)
    }

    @ViewBuilder private var content: some View {
        if let kind = person.agentKind {
            ZStack {
                Color.up2
                AgentLogo(kind: kind, size: size * 0.625).foregroundStyle(Color.ink)
            }
        } else if let image = picture ?? avatarImage(person.id) {
            Image(nsImage: image).resizable().interpolation(.high).scaledToFill()
        } else {
            PixelFace(seed: person.id, color: Hue.of(person).color)
        }
    }

    /// The corner of a face `size` across; a ring drawn round it uses the same.
    package static func radius(_ size: CGFloat) -> CGFloat { size * 0.22 }
}

/// Five by five squares, mirrored left to right, drawn from the person's id.
struct PixelFace: View {
    let seed: String
    let color: Color

    var body: some View {
        let on = Self.pattern(seed)
        Canvas { context, size in
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(color.opacity(0.24)))
            let unit = size.width / 9
            var squares = Path()
            for i in on.indices where on[i] {
                squares.addRect(CGRect(x: unit * CGFloat(2 + i % 5), y: unit * CGFloat(2 + i / 5), width: unit * 1.02, height: unit * 1.02))
            }
            // Filled at once, and a hair over a unit each, so neighbours leave no seam between them.
            context.fill(squares, with: .color(color))
        }
    }

    static func pattern(_ seed: String) -> [Bool] {
        var h = Hue.seed(seed + "j7")
        return (0..<5).flatMap { _ in
            let half = (0..<3).map { _ in
                h = (h ^ (h >> 13)) &* 1_540_483_477
                return (h >> 7) % 100 < 56
            }
            return [half[0], half[1], half[2], half[1], half[0]]
        }
    }
}

/// The faces of who is on something, side by side; past `most` the rest are a number.
package struct Faces: View {
    let people: [Person]
    let size: CGFloat
    let most: Int
    package init(_ people: [Person], size: CGFloat = 20, most: Int = 5) {
        self.people = people
        self.size = size
        self.most = most
    }

    package var body: some View {
        HStack(spacing: 2) {
            ForEach(Array(people.prefix(most).enumerated()), id: \.offset) { Face($1, size: size) }
            if people.count > most {
                Text(verbatim: "+\(people.count - most)").font(.fine).foregroundStyle(Color.faint).padding(.leading, 3)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(people.map(\.name).joined(separator: L.text("、")))
    }
}

/// Who is on something, as up to four small squares in their colors: the mark of a row of the
/// sidebar and of a list. They take turns to blink while at work and step back once it is quiet.
package struct PeopleDots: View {
    package enum Pace { case working, waiting, quiet }

    let people: [Person]
    let pace: Pace
    package init(_ people: [Person], pace: Pace = .quiet) {
        self.people = people
        self.pace = pace
    }

    package var body: some View {
        let shown = Array(people.prefix(4))
        let side: CGFloat = shown.count == 1 ? 9 : 6
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(side), spacing: 2), count: shown.count == 1 ? 1 : 2), spacing: 2) {
            ForEach(Array(shown.enumerated()), id: \.offset) { i, p in
                let dot = RoundedRectangle(cornerRadius: shown.count == 1 ? 2 : 1.5)
                Group {
                    if pace == .working { Blink(color: Hue.of(p).color, after: Double(i) * 0.25).clipShape(dot) } else { dot.fill(Hue.of(p).color) }
                }
                .frame(width: side, height: side)
            }
        }
        .frame(width: 16, height: 16)
        .opacity(pace == .quiet ? 0.5 : 1)
        .help(people.map(\.name).joined(separator: L.text("、")))
        .accessibilityHidden(true)
    }
}
