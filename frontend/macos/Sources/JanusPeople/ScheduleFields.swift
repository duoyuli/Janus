import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// When something is done over and over, as a form sets it (a Loop's, a routine's of the steward):
/// how often, what that leaves to say, and when the server says it comes round next.
package struct ScheduleFields: View {
    @Binding var draft: ScheduleDraft
    /// How often, in the order offered; nil is `none`.
    let often: [ClockSchedule.Kind?]
    /// What having no schedule is called here.
    let none: String
    let checked: ScheduleCheck
    let minuteChoices: [Int]

    package init(draft: Binding<ScheduleDraft>, often: [ClockSchedule.Kind?], none: String, checked: ScheduleCheck, minuteChoices: [Int] = ClockSchedule.minuteChoices) {
        _draft = draft
        self.often = often
        self.none = none
        self.checked = checked
        self.minuteChoices = minuteChoices
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            // The names are longer in English than the sheet is wide.
            ViewThatFits(in: .horizontal) {
                Segmented(often, selection: $draft.often, label: L.text("什么时候"), title: name)
                PickField(L.text("什么时候"), often, selection: $draft.often, title: name)
            }
            // Writing the expression starts from the one the form said.
            .onChange(of: draft.often) { old, new in
                if new == .cron, let old, draft.cron.isEmpty { draft.cron = draft.schedule(old).cron }
            }
            if draft.often != nil {
                HStack(spacing: 10) {
                    finer
                    if let problem = checked.problem {
                        Text(problem).foregroundStyle(Color.del).fixedSize(horizontal: false, vertical: true)
                    } else {
                        // A time goes on the next line whole.
                        FlowLayout(spacing: 4, lines: 2) {
                            ForEach(Array(checked.upcoming.enumerated()), id: \.offset) { Text($1) }
                        }
                        .foregroundStyle(Color.dim)
                        .accessibilityElement(children: .combine)
                    }
                }
                .font(.note)
                .frame(minHeight: 34)
            }
        }
    }

    private func name(_ kind: ClockSchedule.Kind?) -> String {
        switch kind {
        case .minutes: L.text("每几分钟")
        case .hours: L.text("每几小时")
        case .daily: L.text("每天")
        case .weekdays: L.text("工作日")
        case .weekly: L.text("每周")
        case .monthly: L.text("每月")
        case .cron: L.text("自定义")
        case nil: none
        }
    }

    /// What the chosen shape still leaves to say: how many minutes or hours, which day, what time,
    /// or the expression itself.
    @ViewBuilder private var finer: some View {
        let time = TimeFields(hour: $draft.hour, minute: $draft.minute)
        Group {
            switch draft.often {
            case .minutes:
                PickField(L.text("分钟"), minuteChoices, selection: $draft.minutes) { L.text("每 \($0) 分钟") }
            case .hours:
                PickField(L.text("小时"), ClockSchedule.hourChoices, selection: $draft.hours) { $0 == 1 ? L.text("每小时") : L.text("每 \($0) 小时") }
            case .weekly:
                PickField(L.text("星期"), [1, 2, 3, 4, 5, 6, 0], selection: $draft.weekday, title: ClockSchedule.weekday)
                time
            case .monthly:
                PickField(L.text("日"), Array(1...31), selection: $draft.monthDay) { L.text("\($0) 日") }
                time
            case .cron:
                TextField(L.text("分 时 日 月 星期"), text: $draft.cron).field(invalid: checked.problem != nil).font(.mono).frame(width: 190)
                    .accessibilityLabel(L.text("cron 表达式"))
            case .daily, .weekdays: time
            case nil: EmptyView()
            }
        }
        .font(.text)
    }
}
