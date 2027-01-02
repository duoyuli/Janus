import AppKit
import JanusBase
import SwiftUI

/// Someone's face: a digital employee's picture when they have one, else head and shoulders in
/// their color; an Agent itself is its kind's mark on grey.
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
            Silhouette(color: person.hue.color)
        }
    }

    /// The corner of a face `size` across; a ring drawn round it uses the same.
    package static func radius(_ size: CGFloat) -> CGFloat { size * 0.22 }
}

/// Head and shoulders in the person's color: someone who has no picture.
private struct Silhouette: View {
    let color: Color

    var body: some View {
        Canvas { context, size in
            let u = size.width
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(color.opacity(0.2)))
            var person = Path(ellipseIn: CGRect(x: u * 0.33, y: u * 0.2, width: u * 0.34, height: u * 0.34))
            person.addEllipse(in: CGRect(x: u * 0.17, y: u * 0.61, width: u * 0.66, height: u * 0.66))
            context.fill(person, with: .color(color))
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
        let few = people.prefix(4)
        Group {
            // One alone is as a rule: it needs no rows to stand in.
            if few.count == 1 {
                dot(few[0], 0, side: 9, corner: 2)
            } else {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<(few.count + 1) / 2, id: \.self) { row in
                        HStack(spacing: 2) { ForEach(row * 2..<min(row * 2 + 2, few.count), id: \.self) { dot(few[$0], $0, side: 6, corner: 1.5) } }
                    }
                }
            }
        }
        .frame(width: 16, height: 16)
        .opacity(pace == .quiet ? 0.5 : 1)
        .help(people.map(\.name).joined(separator: L.text("、")))
        .accessibilityHidden(true)
    }

    @ViewBuilder private func dot(_ p: Person, _ i: Int, side: CGFloat, corner: CGFloat) -> some View {
        let shape = RoundedRectangle(cornerRadius: corner)
        Group {
            if pace == .working { Blink(color: p.hue.color, after: Double(i) * 0.25).clipShape(shape) } else { shape.fill(p.hue.color) }
        }
        .frame(width: side, height: side)
    }
}
