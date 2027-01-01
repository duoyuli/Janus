using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Control = Microsoft.UI.Xaml.Controls.Control;

namespace Janus.Review;

/// <summary>
/// A request an agent puts in front of the person: who asks, what it is about, then the agent's own options or a form, as the server words them (`AskCard`).
/// What is written in it and what is on its way are the store's (`Asks`), so the card can be made again at any time.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#windows_ui
public sealed partial class RequestCard : View
{
    private readonly Asks asks;
    private readonly AskCard card;
    private readonly bool docked;
    /// <summary>What a change of the drafts or of what is on its way does to the parts there.</summary>
    private readonly List<Action> settle = [];

    private readonly StackPanel about, controls;
    /// <summary>Who asks and from which work, over the title: the first to go where there is no room.</summary>
    private readonly StackPanel head;
    private readonly TextBlock title;
    /// <summary>What <see cref="head"/> takes while it is there.</summary>
    private double headed;
    /// <summary>The lines from the title on, as last laid out.</summary>
    private List<(double Top, double Bottom)> lines = [];
    /// <summary>Scrolls what is asked, over the answers that stay in view.</summary>
    private readonly ScrollViewer? said;
    /// <summary>Under what is cut: that there is more, and the way on.</summary>
    private readonly Button? more;
    /// <summary>How tall the first of what it says is seen, and how much of that who asks takes.</summary>
    private double page = double.PositiveInfinity, over;

    /// <param name="docked">Over the composer: it is answered from the keyboard too, and what it says scrolls over its answers once <see cref="Fit"/> leaves less room.</param>
    /// <param name="showAsked">Brings the conversation's row it is about into view; null where there is none, or the card is in the conversation itself.</param>
    /// <param name="diffs">The edits it asks about, which the record's view keeps by the card's `Seq`.</param>
    public RequestCard(Asks asks, AskCard card, bool docked = false, Action? showAsked = null, IReadOnlyList<CallDiff>? diffs = null)
    {
        (this.asks, this.card, this.docked) = (asks, card, docked);
        about = Parts.Column(Gap, head = Head(), title = Said(card.Title, Face.Strong));
        controls = Parts.Column(10);
        switch (card.Kind)
        {
            case AskCard.Kinds.Question or AskCard.Kinds.Decision: Question(about, controls); break;
            case AskCard.Kinds.Approval: Approval(about, controls, showAsked, diffs ?? []); break;
            case AskCard.Kinds.Plan: Plan(about, controls, showAsked); break;
            case AskCard.Kinds.Link: Link(about, controls); break;
            case AskCard.Kinds.Form: Form(about, controls); break;
            default: Session(about, controls); break;
        }
        // An approval says after them that someone else had it first: folded, it keeps what runs, by whom and why in view.
        List<string> facts = [.. card.Facts.Select(f => L.Text($"{f.Label}：{f.Value}"))];
        if (card.Kind == AskCard.Kinds.Approval && card.Reason.Length > 0) facts.Add(card.Reason);
        if (facts.Count > 0) about.Children.Add(Parts.Column(4, [.. facts.Select(f => Said(f, Face.Note, Theme.Dim))]));
        // Docked, what the options mean makes room for what is asked, by whom and why.
        if (card.Kind == AskCard.Kinds.Approval) Add(docked ? about : controls, string.Join('\n', new[] { card.Impact, card.Always }.Where(s => s.Length > 0)), Face.Note, Theme.Faint);
        // An approval has it at the end of its row of answers, and a conversation as its one answer.
        if (card.Of is not null && card.Kind is not (AskCard.Kinds.Approval or AskCard.Kinds.Session)) controls.Children.Add(There(card.Of));
        controls.Children.Add(OnItsWay());
        if (docked)
        {
            said = new() { Content = about, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
            more = Parts.Link("", ReadOn);
            (more.Height, more.Visibility) = (More - 2, Visibility.Collapsed);
            said.ViewChanged += (_, e) =>
            {
                if (!e.IsIntermediate && said.VerticalOffset == 0) Show(page);
                SayMore();
            };
            about.SizeChanged += (_, _) => Reflowed?.Invoke();
        }
        Content = Frame(said is null ? about : Parts.Column(0, said, more), controls);
        Parts.Named(this, card.Title);
        Watch(asks, () => settle.ForEach(part => part()), Asks.Drafts, Asks.Sending);
    }

    private const double Gap = 10;
    /// <summary>A frame, and the gap over the answers.</summary>
    private const double Around = 40;
    /// <summary>The row that says there is more.</summary>
    private const double More = 22;
    /// <summary>How many lines under the title are seen without scrolling: enough to know what is asked for, by whom and why.</summary>
    private int Read => card.Kind == AskCard.Kinds.Approval ? Math.Max(3, new[] { card.Text, card.Warning, card.Command }.Count(s => s.Length > 0) + card.Facts.Count) : card.Reason.Length > 0 ? 4 : 3;

    public bool Docked => docked;
    /// <summary>What scrolls, and the title in it.</summary>
    public (UIElement Said, UIElement Title) Words => (about, title);
    /// <summary>What it says is laid out another way: how tall it is to be is asked again.</summary>
    public Action? Reflowed { get; init; }

    private bool Ended => said is null || said.VerticalOffset >= said.ScrollableHeight - 1;

    /// <summary>What it says takes under who asks, all of it.</summary>
    private double All => about.ActualHeight - (head.Visibility == Visibility.Visible ? headed : 0);

    /// <summary>The title and the first lines under it.</summary>
    private double First => Math.Min(All, WholeLines.Of(lines, lines.Count(l => l.Top < title.ActualHeight - 1) + Read));

    /// <summary>How tall it is, docked, with all its answers and the first lines of what it says, in a conversation <paramref name="room"/> tall.</summary>
    public double Least(double room)
    {
        if (head.ActualHeight > 0) headed = head.ActualHeight + Gap;
        lines = TextLines.In(about, title, room).FindAll(l => l.Top >= 0);
        return Around + controls.ActualHeight + headed + First + (First < All ? More : 0);
    }

    /// <summary>Makes it no taller than <paramref name="most"/>, docked: what it says is cut under a line, and who asks goes before its first lines do.</summary>
    public void Fit(double most)
    {
        if (said is null || more is null) return;
        var room = most - Around - controls.ActualHeight;
        var whole = room >= headed + All - 1;
        if (!whole) room -= More;
        var heads = whole || room >= headed + First;
        over = heads ? headed : 0;
        head.Visibility = heads ? Visibility.Visible : Visibility.Collapsed;
        var first = whole ? double.PositiveInfinity : over + Math.Max(WholeLines.Cut(lines, room - over), WholeLines.Of(lines, 1));
        // Asked again as it is as tall as it was, it stays at the page being read.
        if (first != page) Show(page = first);
        more.Visibility = whole ? Visibility.Collapsed : Visibility.Visible;
        SayMore();
    }

    /// <summary>What is seen of what it says is <paramref name="height"/> tall, no more than the first of it is. The row under it takes up the rest: the card stays as tall as it is.</summary>
    private void Show(double height)
    {
        if (said is null || more is null) return;
        said.MaxHeight = height;
        more.Margin = new(-4, 2 + (height < page ? page - height : 0), 0, 0);
    }

    /// <summary>On to the lines after those seen, or from the last back to the first.</summary>
    private void ReadOn()
    {
        if (said is null) return;
        if (Ended)
        {
            said.ChangeView(null, 0, null);
            return;
        }
        var top = said.VerticalOffset - over;
        var seen = top + said.ViewportHeight;
        var (from, height) = WholeLines.Next(TextLines.In(about, title, seen + 2 * page).FindAll(l => l.Top >= 0), top, seen, All, page);
        Show(height);
        // How far it scrolls is as far as its height lets it.
        said.UpdateLayout();
        said.ChangeView(null, from + over, null);
    }

    private void SayMore()
    {
        if (more is null) return;
        var says = Ended ? L.Text("看完了，回到开头") : L.Text("还有内容，往下看");
        ((TextBlock)more.Content).Text = says;
        AutomationProperties.SetName(more, says);
    }

    private static Border Frame(FrameworkElement about, StackPanel controls) =>
        new() { Child = Parts.Column(10, about, controls), Background = Theme.YouGround, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };

    private StackPanel Head()
    {
        var speaker = SpeakerLine.Of(asks.Record.Root, card.Of is { } work ? new(work.By, Leads: false) : asks.Record.Who(card.Member));
        var who = Parts.Row(8, 1, speaker, Parts.Text(card.Pill.Text, Face.Note, Theme.You), card.Code.Length == 0 ? null : Parts.Text(card.Code, Face.MonoText, Theme.Faint), EventTime.Of(Format.Clock(card.At), card.Seq, card.Of is null ? asks.Record.Audited : null));
        return Parts.Column(Gap, who, card.Of is { } from ? Said(L.Text($"来自：{from.Title}"), Face.Note, Theme.Dim) : null);
    }

    // MARK: Parts

    /// <summary>Words of the request, which the person can select.</summary>
    private static TextBlock Said(string text, Face face, Brush? color = null)
    {
        var said = Parts.Text(text, face, color, wrap: true);
        said.IsTextSelectionEnabled = true;
        return said;
    }

    private static void Add(StackPanel to, string text, Face face, Brush? color = null)
    {
        if (text.Length > 0) to.Children.Add(Said(text, face, color));
    }

    /// <summary>Said as soon as an answer goes, until its card goes too.</summary>
    private TextBlock OnItsWay()
    {
        var words = Parts.Text(L.Text("正在送出…"), Face.Note, Theme.Dim);
        AutomationProperties.SetLiveSetting(words, AutomationLiveSetting.Polite);
        settle.Add(() => words.Visibility = asks.Sent(card) ? Visibility.Visible : Visibility.Collapsed);
        return words;
    }

    /// <summary>Takes clicks while the card can be answered and <paramref name="also"/> holds.</summary>
    private T Live<T>(T control, Func<bool>? also = null) where T : Control
    {
        settle.Add(() => control.IsEnabled = asks.Open(card) && also?.Invoke() != false);
        return control;
    }

    // MARK: A question, a decision

    /// <summary>An option answers at once, with what is written as a note to it; without one, what is written is the answer.</summary>
    private void Question(StackPanel about, StackPanel controls)
    {
        Add(about, card.Text, Face.Text);
        Add(about, card.Reason, Face.Note, Theme.Dim);
        if (card.Options.Count > 0)
        {
            var options = new Flow { Down = 8 };
            foreach (var option in card.Options)
            {
                var button = Parts.Plain(option, () => _ = asks.Answer(card, option));
                var words = new TextBlock { Text = option, TextWrapping = TextWrapping.Wrap };
                button.Content = option != card.Recommend ? words : Parts.Row(7, 0, words, Parts.Text(L.Text("建议"), Face.Fine, Theme.Dim));
                if (option == card.Recommend) AutomationProperties.SetHelpText(button, L.Text("建议"));
                options.Children.Add(Live(button));
            }
            controls.Children.Add(options);
        }
        var label = card.Options.Count == 0 ? L.Text("你的回答") : L.Text("补充说明，或写别的回答");
        void Written()
        {
            if (asks.Written(card)) _ = asks.Answer(card);
        }
        var note = Live(new TextField(label, asks.Note(card), text => asks.Note(card, text), label, lines: 34, enter: Written));
        settle.Add(() => note.Show(asks.Note(card)));
        var answer = Live(Parts.Primary(L.Text("回答"), Written), () => asks.Written(card));
        answer.VerticalAlignment = VerticalAlignment.Bottom;
        if (card.Options.Count > 0) settle.Add(() => answer.Visibility = asks.Written(card) ? Visibility.Visible : Visibility.Collapsed);
        controls.Children.Add(Parts.Row(8, 0, note, answer));
        Add(controls, card.Footnote, Face.Note, Theme.Faint);
    }

    // MARK: An approval

    /// <summary>The agent's own options, in its order; the server marks the one it suggests, the plain refusal and any that cannot be picked.</summary>
    private void Approval(StackPanel about, StackPanel controls, Action? showAsked, IReadOnlyList<CallDiff> diffs)
    {
        Add(about, card.Text, Face.Note);
        Add(about, card.Warning, Face.Note, Theme.You);
        // Docked, all of what it asks scrolls together.
        var tallest = docked ? double.PositiveInfinity : 240;
        if (card.Command.Length > 0) about.Children.Add(Code.Block(card.Command, tallest));
        foreach (var diff in diffs)
        {
            // Over it: under a change this long nobody would come to it before they answer.
            if (diff.Rest > 0) Add(about, L.Text($"下面的改动还有 {diff.Rest} 行没有显示"), Face.Note, Theme.You);
            about.Children.Add(Code.Diff(diff, card.Of?.Folder ?? asks.Record.Folder, tallest));
        }
        var answers = new Flow { Down = 8 };
        foreach (var action in card.Actions)
        {
            void Choose() => _ = asks.Choose(card, action);
            var button = action.Prominent ? Parts.Primary(action.Label, Choose) : Parts.Plain(action.Label, Choose);
            var key = !docked ? "" : action.Prominent ? L.Text("输入框空着时按 Ctrl+Enter") : action.Deny ? L.Text("输入框空着时按 Ctrl+Backspace") : "";
            answers.Children.Add(Parts.Helped(Live(button, () => !action.Disabled), string.Join(L.Text("；"), new[] { action.Help, key }.Where(s => s.Length > 0))));
        }
        if (showAsked is not null)
        {
            var look = Parts.Link(L.Text("在对话里看"), showAsked);
            answers.Children.Add(Parts.Helped(look, L.Text("滚到对话里它要批准的那一步")));
        }
        if (card.Of is { } work) answers.Children.Add(There(work));
        controls.Children.Add(answers);
    }

    private Button There(AskOrigin work) => Parts.Link(L.Text("打开这件活"), () => asks.Record.Open(work));

    // MARK: A link, a form

    private void Link(StackPanel about, StackPanel controls)
    {
        Add(about, card.Text, Face.Text);
        // The agent wrote it: shown whole, so the person sees where it leads. Only a page of the web opens.
        if (Uri.TryCreate(card.Url, UriKind.Absolute, out var url) && url.Scheme is "http" or "https")
        {
            var open = new HyperlinkButton { Content = new TextBlock { Text = card.Url, FontFamily = Face.Code, FontSize = Face.Note.Size, TextWrapping = TextWrapping.Wrap }, Padding = new(0), Foreground = Theme.Accent };
            Parts.Named(open, card.Url);
            open.Click += (_, _) => asks.Record.Root.Services.Effects.Open(url);
            about.Children.Add(open);
        }
        else Add(about, card.Url, Face.MonoText);
        controls.Children.Add(Parts.Line(8, Live(Parts.Primary(L.Text("我已完成"), () => _ = asks.Answer(card))), Live(Parts.Plain(L.Text("拒绝"), () => _ = asks.Refuse(card, "decline")))));
        Add(controls, card.Footnote, Face.Note, Theme.Faint);
    }

    private void Form(StackPanel about, StackPanel controls)
    {
        Add(about, card.Text, Face.Text);
        about.Children.Add(Questions());
        var send = Live(Parts.Primary(L.Text("提交"), () => _ = asks.Answer(card)), () => asks.Missing(card).Count == 0);
        var skip = Live(Parts.Plain(L.Text("跳过"), () => _ = asks.Refuse(card, "decline")));
        var cancel = Live(Parts.Plain(L.Text("取消请求"), () => _ = asks.Refuse(card, "cancel")));
        var buttons = new Flow { Down = 8 };
        buttons.Children.Add(send);
        buttons.Children.Add(Parts.Helped(skip, L.Text("跳过，让 Agent 接着干")));
        buttons.Children.Add(Parts.Helped(cancel, L.Text("告诉 Agent 取消这次请求")));
        controls.Children.Add(buttons);
        var foot = Said("", Face.Note);
        settle.Add(() =>
        {
            var missing = asks.Missing(card);
            foot.Text = missing.Count == 0 ? card.Footnote : L.Text($"还有必填项：{string.Join(L.Text("、"), missing)}");
            foot.Foreground = missing.Count == 0 ? Theme.Faint : Theme.You;
            foot.Visibility = foot.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        });
        controls.Children.Add(foot);
    }

    // MARK: A conversation that waits for a word

    private void Session(StackPanel about, StackPanel controls)
    {
        Add(about, card.Text, Face.Note, Theme.Dim);
        if (card.Of is { } of)
        {
            var there = Parts.Primary(L.Text("打开这件活"), () => asks.Record.Open(of));
            there.HorizontalAlignment = HorizontalAlignment.Left;
            controls.Children.Add(there);
            return;
        }
        if (card.Session is not { } session) return;
        var open = Parts.Primary(session == SessionTarget.Lead ? L.Text("回复") : L.Text("打开会话"), () => asks.Record.OpenSession(session));
        open.HorizontalAlignment = HorizontalAlignment.Left;
        controls.Children.Add(open);
    }
}
