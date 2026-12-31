using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Review;

/// <summary>
/// How what was done with the collaboration tools looks (`Shown`), the same in a task, a chat and the steward's conversation: a card for what the person follows or answers, a line for what was
/// done to work that is there already. The server says all of it; here is only how it is laid out.
/// </summary>
/// <param name="beside">Where the links in what was written lead.</param>
public sealed class ShownViews(IDoors doors, Beside? beside = null)
{
    /// <summary>A line is as wide as its words, a name in it no wider than this.</summary>
    private const double Name = 260;
    /// <summary>Where what a line opens to begins: under its words.</summary>
    private const double Inset = 38;

    /// <summary>What the person opened. A line drawn again keeps it.</summary>
    public HashSet<string> Opened { get; } = [];

    private AppStore Root => doors.Root;

    // MARK: A line

    /// <param name="key">Which line of the page it is.</param>
    /// <param name="who">Who did it, where what is above does not say.</param>
    /// <param name="subtask">The subtask it is about, where that is not plain.</param>
    public StackPanel Act(string key, Shown.Act act, Person? who = null, string? subtask = null)
    {
        var ink = act.Loud ? Theme.You : Theme.Faint;
        var said = string.Join(' ', new[] { who?.Name, subtask, act.Words }.Where(s => !string.IsNullOrEmpty(s)));
        // Work it left going is in view as it is; anything else is behind the line.
        var behind = act.Body is Shown.Act.Under.Text or Shown.Act.Under.Change;
        // What was said does not fit in the line: that is behind it too.
        var cut = false;
        var column = Parts.Column(6);
        void Turn()
        {
            if (!behind && !cut) return;
            if (!Opened.Add(key)) Opened.Remove(key);
            Lay(focus: true);
        }
        void Lay(bool focus)
        {
            column.Children.Clear();
            var open = Opened.Contains(key);
            var folds = behind || cut;
            var line = Words(act, ink, who, subtask, Cut);
            var mark = Marks.Of(act.Icon, ink);
            Button? arrow = null;
            if (folds)
            {
                arrow = Parts.Bare(Parts.Line(5, Parts.Symbol(open ? Icon.ChevronDown : Icon.ChevronRight, 9, Theme.Faint), mark), said, Turn);
                AutomationProperties.SetItemStatus(arrow, open ? L.Text("已展开") : L.Text("已收起"));
                Alone(arrow);
            }
            FrameworkElement head = arrow is not null ? arrow : new Border { Child = mark, Padding = new(14, 0, 0, 0) };
            (head.VerticalAlignment, head.MinHeight) = (VerticalAlignment.Top, 20);
            var row = Parts.Row(6, 1, head, line);
            ToolTipService.SetToolTip(row, said);
            // A click anywhere on the line does what the arrow before it does, on the room beside its words too.
            row.Background = Theme.Clear;
            row.Tapped += (_, _) => Turn();
            column.Children.Add(row);
            // What the line opens to has all that was said.
            if (open && cut && !behind)
            {
                var whole = Quoted(Read(act.Said, Theme.Dim));
                whole.Margin = new(Inset, 0, 0, 0);
                column.Children.Add(whole);
            }
            if ((open || !behind) && Under(act.Body) is { } under)
            {
                under.Margin = new(Inset, 0, 0, 0);
                column.Children.Add(under);
            }
            if (focus) arrow?.Focus(FocusState.Programmatic);
        }
        // The line is still being laid out when it says so.
        void Cut(bool now) => column.DispatcherQueue.TryEnqueue(() =>
        {
            if (now == cut) return;
            cut = now;
            Lay(focus: false);
        });
        Lay(focus: false);
        return Parts.Named(column, said);
    }

    /// <param name="cut">Told whether what was said is cut short, each time that changes.</param>
    private FrameworkElement Words(Shown.Act act, Brush ink, Person? who, string? subtask, Action<bool> cut)
    {
        // A sentence with no name in it reads on in the next lines.
        if (who is null && subtask is null && act.Said.Length == 0 && act.Spans.All(s => s.Open is null))
        {
            var all = Parts.Text(act.Words, Face.Note, ink, wrap: true);
            (all.MaxLines, all.TextTrimming) = (3, TextTrimming.CharacterEllipsis);
            return all;
        }
        var line = new OneLine { VerticalAlignment = VerticalAlignment.Center };
        if (who is not null)
        {
            line.Children.Add(new Avatar(Root, who, 16));
            line.Children.Add(Parts.Between($" {who.Name} ", Face.Note, ink, wrap: true));
        }
        if (subtask is not null)
        {
            Add(line, new(subtask, new Shown.Place.Subtask(subtask)), ink);
            line.Children.Add(Parts.Between(" ", Face.Note, ink));
        }
        foreach (var span in act.Spans) Add(line, span, ink);
        if (act.Said.Length > 0)
        {
            var said = Parts.Text(act.Said, Face.Note, act.Loud ? ink : Theme.Dim);
            said.IsTextTrimmedChanged += (words, _) => cut(words.IsTextTrimmed);
            line.Children.Add(said);
            line.Yields.Add(said);
        }
        if (act.Tail.Length > 0) line.Children.Add(Parts.Between($" · {act.Tail}", Face.Note, ink, wrap: true));
        return line;
    }

    /// <summary>Names and words one after another, each name opening what it names.</summary>
    private OneLine Line(IEnumerable<Shown.Span> spans, Brush ink)
    {
        var line = new OneLine();
        foreach (var span in spans) Add(line, span, ink);
        return line;
    }

    private void Add(OneLine line, Shown.Span span, Brush ink)
    {
        if (span.Open is not { } to)
        {
            line.Children.Add(Parts.Between(span.Text, Face.Note, ink, wrap: true));
            return;
        }
        var name = Named(span.Text, to);
        line.Children.Add(name);
        line.Yields.Add(name);
    }

    /// <summary>A name that opens what it names.</summary>
    private Button Named(string name, Shown.Place to, Face? face = null)
    {
        var words = Parts.Text(name, face ?? Face.Note, Theme.Ink);
        (words.TextDecorations, words.MaxWidth) = (Windows.UI.Text.TextDecorations.Underline, Name);
        var button = Parts.Bare(words, L.Text($"打开「{name}」"), () => doors.Go(to));
        // What shows under the pointer reaches past the name, over the words beside it: the name itself stands as close to them as any word.
        (button.Padding, button.BorderThickness, button.Margin, button.VerticalAlignment) = (new(3, 0, 3, 1), new(0), new(-3, 0, -3, 0), VerticalAlignment.Center);
        ToolTipService.SetToolTip(button, L.Text($"打开「{name}」"));
        Alone(button);
        return button;
    }

    /// <summary>A click on a button in a line is the button's alone, not the line's too.</summary>
    private static void Alone(Button button) => button.Tapped += (_, e) => e.Handled = true;

    private FrameworkElement? Under(Shown.Act.Under? body)
    {
        switch (body)
        {
            case Shown.Act.Under.Text(var words):
                return Quoted(Markdown(words));
            case Shown.Act.Under.Change(var parts):
                return Quoted(Parts.Facts([.. parts.Select(p => (p.Label, (UIElement?)Markdown(p.Text)))]));
            case Shown.Act.Under.Work(var title, var items):
                return Parts.Column(4, Parts.Text(title, Face.Note, Theme.Dim, wrap: true), Ruled(items.Select(Left)));
            default:
                return null;
        }
    }

    /// <summary>Work that goes on after what handed it out was stopped, with a Stop of its own.</summary>
    private Grid Left(Dispatched item) => Parts.Row(10, 1, new Avatars(Root, item.People, 16, 1), Start(Named(item.Title, new Shown.Place.Record(item.Id, item.Owner))), DispatchedCard.State(item),
        item.CanStop ? Parts.Named(Parts.Link(L.Text("停止"), () => _ = doors.Stop(item)), L.Text($"停止「{item.Title}」")) : null);

    // MARK: A question, an approval, a form

    /// <summary>One that waits on nobody, or on someone other than the person: who asks whom, what, and who settled it with what. One that waits on the person is answered on its `RequestCard`.</summary>
    /// <param name="who">Who asks; null where the page does not know them.</param>
    public Border Asked(Shown.Asked asked, Person? who)
    {
        var line = Read(asked.Line);
        line.VerticalAlignment = VerticalAlignment.Center;
        var state = Parts.Text(asked.State.Text, Face.Note, asked.You ? Theme.You : Theme.Faint);
        var head = Parts.Row(8, 1, who is null ? null : new Avatar(Root, who, 20), line, asked.Code.Length == 0 ? null : Parts.Text(asked.Code, Face.MonoText, Theme.Faint), state);
        return Card(Parts.Column(8,
            head, asked.From.Count == 0 ? null : Line(asked.From, Theme.Dim), asked.Text.Length == 0 ? null : asked.Markdown ? Markdown(asked.Text) : Read(asked.Text, Theme.Ink, Face.Text), asked.Command.Length == 0 ? null : Code.Block(asked.Command, 160),
            asked.Answer.Length > 0 || asked.Options.Count == 0 ? null : Read(L.Text($"可选：{string.Join(" / ", asked.Options.Select(o => o == asked.Recommend ? L.Text($"{o}（建议）") : o))}")),
            Said(asked.Why, Theme.Faint), Said(asked.Came, Theme.Faint), Said(asked.Answer, Theme.Dim), Said(asked.Note, Theme.Dim)), $"{asked.Line} · {asked.State.Text}");
    }

    /// <summary>In the conversation, of one that is answered over the box.</summary>
    public static Grid Docked(Shown.Asked asked)
    {
        var words = L.Text("在输入框上方回答");
        // Not the card's title, which says who waits for whom a second time.
        var what = asked.Text.Length > 0 ? asked.Text : asked.Command;
        var line = Parts.Row(6, 1, Parts.Symbol(Icon.ArrowDown, 11, Theme.You), Parts.Text(L.Text($"{asked.Line}：{what.Split('\n')[0]}"), Face.Note, Theme.You), Parts.Text($"· {words}", Face.Note, Theme.You));
        line.HorizontalAlignment = HorizontalAlignment.Left;
        ToolTipService.SetToolTip(line, what);
        return line;
    }

    // MARK: What was handed in, and found

    public Border Submitted(Shown.Submitted submitted, Person who) => Card(Parts.Column(10,
        Parts.Row(8, 1, new Avatar(Root, who, 20), Parts.Text(submitted.Title, Face.Note, Theme.Dim), submitted.Again.Length == 0 ? null : Parts.Tag(submitted.Again)), Inside(submitted)), submitted.Title);

    /// <summary>What it says: its words, what it says is missing, what it left as it was.</summary>
    public StackPanel Inside(Shown.Submitted submitted) => Parts.Column(10, submitted.Text.Length == 0 ? null : Markdown(submitted.Text),
        submitted.Gaps.Count == 0 ? null : Ruled(submitted.Gaps.Select(g => Markdown(g))), Said(submitted.Unchanged, Theme.Dim));

    public Border Found(Shown.Found found, Person who) => Card(Parts.Column(8,
        Parts.Row(8, 1, new Avatar(Root, who, 20), Parts.Text(who.Name, Face.Note, Theme.Dim)), Parts.Text(found.Title, Face.Strong, wrap: true), Inside(found)), found.Title);

    public StackPanel Inside(Shown.Found found) => Parts.Column(8, found.Issues.Count == 0 ? null : Ruled(found.Issues.Select(i => Issue(i))), Said(found.Still, Theme.Dim), Said(found.Resolved, Theme.Dim));

    /// <summary>Something found wrong: its number, what it is and rests on, and how it stands.</summary>
    /// <param name="listed">It is where it is listed: its number opens nothing.</param>
    public Grid Issue(SubtaskPage.Issue issue, bool listed = false)
    {
        FrameworkElement? number = issue.Id.Length == 0 ? null : listed ? Parts.Text(issue.Id, Face.MonoText, Theme.Faint) : Named(issue.Id, new Shown.Place.Issue(issue.Id), Face.MonoText);
        var state = Parts.Text(issue.Pill.Text, Face.Note, issue.Pill.Tone is Tone.Amber or Tone.Red ? Theme.You : Theme.Faint);
        foreach (var at in new[] { number, state })
            if (at is not null) at.VerticalAlignment = VerticalAlignment.Top;
        return Parts.Row(8, 1, number, Parts.Column(2, Markdown(issue.Text), issue.Detail.Length == 0 ? null : Markdown(issue.Detail, Theme.Dim, Face.Note)), state);
    }

    // MARK: What was brought to a branch

    /// <param name="changes">Shows the changes, where the page has them.</param>
    public Border Brought(Shown.Brought brought, Action? changes = null)
    {
        var title = Read(brought.Title, Theme.Ink, Face.Strong);
        var mark = Marks.Of("arrow.triangle.merge", Theme.Dim, 16);
        mark.VerticalAlignment = VerticalAlignment.Top;
        var from = brought.Work.Count == 0 && changes is null ? null : new Flow { Across = 14, Margin = new(brought.Work.Count == 0 ? -4 : 0, 0, 0, 0) };
        if (brought.Work.Count > 0) from!.Children.Add(Line(brought.Work, Theme.Dim));
        if (changes is not null) from!.Children.Add(Parts.Link(L.Text("看改动"), changes));
        StackPanel? undo = null;
        if (brought.UndoLine.Length + brought.Undo.Length > 0)
        {
            undo = Parts.Column(4, Said(brought.UndoLine, Theme.Faint));
            if (brought.Undo.Length > 0)
            {
                var copy = Parts.Symbol(Icon.Copy, L.Text("复制命令"), () =>
                {
                    Root.Services.Effects.Copy(brought.Undo);
                    Root.Show(L.Text("已复制"));
                }, Theme.Faint, 12);
                copy.VerticalAlignment = VerticalAlignment.Top;
                var command = Parts.Row(6, 0, Read(brought.Undo, Theme.Dim, Face.MonoText), copy);
                (command.ColumnDefinitions[0].Width, command.HorizontalAlignment) = (new(1, GridUnitType.Star), HorizontalAlignment.Left);
                undo.Children.Add(command);
            }
        }
        var said = string.Join(" · ", new[] { brought.Title, brought.Files }.Where(s => s.Length > 0));
        return Card(Parts.Row(8, 1, mark, Parts.Column(6, Parts.Row(8, 0, title, brought.Files.Length == 0 ? null : Parts.Text(brought.Files, Face.Note, Theme.Faint)), from, Said(brought.Why, Theme.Dim), undo)), said);
    }

    // MARK: Parts

    private MarkdownView Markdown(string words, Brush? ink = null, Face? face = null)
    {
        var view = new MarkdownView(Root.Services.Effects, ink, face, beside);
        view.Show(words);
        return view;
    }

    private static TextBlock Read(string words, Brush? ink = null, Face? face = null)
    {
        var text = Parts.Text(words, face ?? Face.Note, ink ?? Theme.Dim, wrap: true);
        text.IsTextSelectionEnabled = true;
        return text;
    }

    private static TextBlock? Said(string words, Brush ink) => words.Length == 0 ? null : Read(words, ink);

    private static T Start<T>(T on) where T : FrameworkElement
    {
        on.HorizontalAlignment = HorizontalAlignment.Left;
        return on;
    }

    /// <summary>One under another, a rule over each.</summary>
    private static StackPanel Ruled(IEnumerable<UIElement> rows) =>
        Parts.Column(0, [.. rows.Select(r => new Border { Child = r, Padding = new(0, 7, 0, 7), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) })]);

    /// <summary>What an agent wrote, opened from its line.</summary>
    private static Border Quoted(UIElement words) => new() { Child = words, Background = Theme.Up, CornerRadius = Radius.Control, Padding = new(12, 10, 12, 10) };

    private static Border Card(UIElement inside, string name) => Parts.Named(new Border
    {
        Child = inside, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 12, 16, 12),
    }, name);
}
