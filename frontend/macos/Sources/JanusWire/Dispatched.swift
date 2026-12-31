import JanusBase

// What a conversation handed out to others, as the server words it (`page.dispatched` of the view, the
// `dispatched` and `handedBack` lines, `under` of a record's row, `of` of a card).

/// Another record as this one's page names it: where it is read and answered, what it is called, who does it.
package struct RecordRef: Equatable {
    package let id: String
    package let owner: Owner
    package let title: String
    package let people: [Person]

    package init(id: String, owner: Owner, title: String, people: [Person]) {
        self.id = id
        self.owner = owner
        self.title = title
        self.people = people
    }

    init?(_ j: JSON) {
        guard let id = j["id"].string else { return nil }
        self.init(id: id, owner: Owner(j["owner"].str), title: j["title"].str, people: j["people"].array.map(Person.init))
    }

    package static func == (a: RecordRef, b: RecordRef) -> Bool {
        a.id == b.id && a.owner == b.owner && a.title == b.title && a.people.map(\.name) == b.people.map(\.name)
    }
}

/// All a conversation handed out: how much is under way, in words, and each piece, what waits on the person
/// first, what is done last.
package struct Dispatched {
    /// 「2 件在做」, and what waits on the person after it; both empty once all is done.
    package let line: String
    package let waitingLine: String
    package let waiting: Int
    package let items: [DispatchedItem]

    init?(_ j: JSON) {
        guard !j.isNull else { return nil }
        line = j["line"].str
        waitingLine = j["waitingLine"].str
        waiting = j["waiting"].int ?? 0
        items = j["items"].array.compactMap(DispatchedItem.init)
    }

    package func item(_ id: String) -> DispatchedItem? { items.first { $0.id == id } }
}

/// One piece of work handed out, as it stands now.
package struct DispatchedItem: Identifiable {
    package let ref: RecordRef
    /// Who does it, in a word: a person's or a team's name.
    package let who: String
    /// Where it went, in a sentence: 「派给 Codex」, 「交给 Janus 项目的主控」.
    package let to: String
    /// Where it changes files, when that is not a copy of its own.
    package let place: String
    package let state: (String, Tone)
    /// What it is doing, or what came of it.
    package let detail: String
    /// It waits on the person.
    package let waiting: Bool
    package let canStop: Bool
    package var id: String { ref.id }

    package init?(_ j: JSON) {
        guard let ref = RecordRef(j) else { return nil }
        self.ref = ref
        who = j["who"].string ?? ref.people.first?.name ?? ""
        to = j["to"].string ?? who
        place = j["place"].str
        state = servedPill(j["state"])
        detail = j["detail"].str
        waiting = j["waiting"].truthy
        canStop = j["canStop"].truthy
    }
}

/// Who handed a piece of work out, in words: 「项目主控派给求伯君」.
package struct HandedOut {
    package let line: String
    package let people: [Person]
    /// The person's own words, when the steward passed them on; empty otherwise.
    package let words: String
    /// It is the conversation the page leads back to (`Page.from`).
    package let back: Bool

    init?(_ j: JSON) {
        guard let line = j["line"].string else { return nil }
        self.line = line
        people = j["people"].array.map(Person.init)
        words = j["words"].str
        back = j["back"].truthy
    }
}

/// The conversation that handed out the work a page is of.
package struct DispatchedFrom {
    package let id: String
    /// A conversation others were brought into is a task's from then on.
    package let owner: Owner
    package let title: String

    init?(_ j: JSON) {
        guard let id = j["id"].string else { return nil }
        self.id = id
        owner = Owner(j["owner"].str)
        title = j["title"].str
    }
}

/// What came back from a piece of work: a line while folded, the whole of it as Markdown.
package struct HandedBack {
    package let id: String
    package let people: [Person]
    package let who: String
    package let title: String
    package let line: String
    package let text: String
    /// What it asked instead: its card then, not the line.
    package let asked: Shown.Asked?

    init(_ j: JSON) {
        id = j["id"].str
        asked = j["asked"].isNull ? nil : Shown.Asked(j["asked"])
        people = j["people"].array.map(Person.init)
        who = j["who"].str
        title = j["title"].str
        line = j["line"].str
        text = j["text"].str
    }
}
