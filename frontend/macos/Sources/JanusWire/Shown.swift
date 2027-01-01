import JanusBase

/// How a conversation shows what was done with the collaboration tools, as the server words it
/// (`backend/crates/janus-model/src/shown.rs`): a line for something done to work that is there
/// already, a card for a question, a result, what a critique found and what was brought to a branch.
/// The steward's conversation has the same.
package enum Shown {
    /// What a click on a place in a line opens.
    package enum Open: Equatable {
        case record(id: String, owner: Owner)
        case subtask(String)
        case issue(String)

        init?(_ j: JSON) {
            let id = j["id"].str
            switch j["kind"].str {
            case "record": self = .record(id: id, owner: Owner(j["owner"].str))
            case "subtask": self = .subtask(id)
            case "issue": self = .issue(id)
            default: return nil
            }
        }
    }

    /// A piece of a line; the pieces stand one after another as they are.
    package struct Span: Equatable {
        package let text: String
        package let open: Open?

        init(_ j: JSON) {
            text = j["text"].str
            open = Open(j["open"])
        }
    }

    /// Work that goes on after what handed it out was stopped.
    package struct Left: Identifiable {
        package let ref: RecordRef
        package let state: (String, Tone)
        package let canStop: Bool
        /// Who handed it out, and hears that it stopped.
        package let told: String?
        package var id: String { ref.id }

        init?(_ j: JSON) {
            guard let ref = RecordRef(j) else { return nil }
            self.ref = ref
            state = servedPill(j["state"])
            canStop = j["canStop"].truthy
            told = j["told"].string
        }
    }

    /// What a line opens to.
    package enum Body {
        case text(String)
        /// What was changed: each side under its label.
        case change([(label: String, text: String)])
        /// Work that goes on, each piece with its own Stop: in view without a click.
        case work(title: String, items: [Left])

        init?(_ j: JSON) {
            switch j["kind"].str {
            case "text": self = .text(j["text"].str)
            case "change": self = .change(j["parts"].array.map { ($0["label"].str, $0["text"].str) })
            case "work": self = .work(title: j["title"].str, items: j["items"].array.compactMap(Left.init))
            default: return nil
            }
        }
    }

    /// One line: something done to work, a question or an issue that is there already.
    package struct Act {
        /// The SF Symbol before it.
        package let icon: String
        package let spans: [Span]
        /// The opening of what was said with it.
        package let said: String
        /// What came of it.
        package let tail: String
        /// Only when it needs the person's eye.
        package let tone: Tone?
        package let body: Body?

        package init(_ j: JSON) {
            icon = j["icon"].str
            spans = j["spans"].array.map(Span.init)
            said = j["said"].str
            tail = j["tail"].str
            tone = Tone(rawValue: j["tone"].str)
            body = Body(j["body"])
        }

        /// The line as one text.
        package var line: String { spans.map(\.text).joined() + said + (tail.isEmpty ? "" : " · " + tail) }
    }

    /// A question, an approval or a form: who asks whom, what, and who settled it with what.
    package struct Asked {
        /// The request it is (`ServedCard.key`; of other work, `asks(_:)`).
        package let key: String
        /// 「#4」; empty for one from before requests had numbers.
        package let code: String
        /// Who asks, a member of the record whose page it is.
        package let by: String
        /// Their face, where that page is not one of theirs: the steward's.
        package let face: Person?
        package let line: String
        /// The work it is of, when that is another record.
        package let from: [Span]
        package let text: String
        /// It is a plan, which `text` has whole; empty when the agent's reply right above it says it.
        package let plan: Bool
        /// `text` is Markdown; an approval's names a step, a command or a path as it is written.
        package let markdown: Bool
        /// What an approval would run, to the letter.
        package let command: String
        /// What is asked, in a line: a question in words, a command as it is.
        package var what: String { text.isEmpty ? command : text }
        package let options: [String]
        package let recommend: String
        package let why: String
        /// How it came to the person when somebody else was asked first.
        package let came: String
        package let state: (String, Tone)
        package let answer: String
        /// What went with the answer.
        package let note: String
        /// It waits for the person now.
        package let you: Bool

        package init(_ j: JSON) {
            key = j["key"].str
            code = j["code"].str
            by = j["by"].str
            face = j["face"].isNull ? nil : Person(j["face"])
            line = j["line"].str
            from = j["from"].array.map(Span.init)
            text = j["text"].str
            plan = j["plan"].truthy
            markdown = j["markdown"].truthy
            command = j["command"].str
            options = j["options"].strings
            recommend = j["recommend"].str
            why = j["why"].str
            came = j["came"].str
            state = servedPill(j["state"])
            answer = j["answer"].str
            note = j["note"].str
            you = j["you"].truthy
        }

        /// Whether `card` is what the person answers it with: its own, or that of the work it is of.
        package func asks(_ card: ServedCard) -> Bool {
            guard !key.isEmpty else { return false }
            guard let of = card.of?.ref else { return card.key == key }
            return card.key == "\(of.id)/\(key)"
        }
    }

    /// A collaborator's result as it was handed in.
    package struct Submitted {
        package let title: String
        /// 「第 2 次」.
        package let again: String
        package let text: String
        package let gaps: [String]
        /// What was sent back and left as it is.
        package let unchanged: String

        init(_ j: JSON) {
            title = j["title"].str
            again = j["again"].str
            text = j["text"].str
            gaps = j["gaps"].strings
            unchanged = j["unchanged"].str
        }
    }

    /// What a critique came back with.
    package struct Found {
        package let title: String
        package let tone: Tone
        package let issues: [IssueLine]
        /// 「之前的还在：I1」.
        package let still: String
        /// 「确认已经解决：I2」.
        package let resolved: String

        init(_ j: JSON) {
            title = j["title"].str
            tone = j.tone()
            issues = j["issues"].array.map(IssueLine.init)
            still = j["still"].str
            resolved = j["resolved"].str
        }
    }

    /// What was brought to a branch, and how it is taken back.
    package struct Brought {
        package let title: String
        package let files: String
        /// The work it came from, when that is another record.
        package let work: [Span]
        package let why: String
        package let undoLine: String
        /// The command that takes it back, when one does.
        package let undo: String

        init(_ j: JSON) {
            title = j["title"].str
            files = j["files"].str
            work = j["work"].array.map(Span.init)
            why = j["why"].str
            undoLine = j["undoLine"].str
            undo = j["undo"].str
        }
    }
}
