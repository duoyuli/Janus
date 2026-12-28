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

    /// <param name="docked">Over the composer: it is answered from the keyboard too. It is as tall as what it says, and what holds it scrolls.</param>
    /// <param name="showAsked">Brings the conversation's row it is about into view; null where there is none, or the card is in the conversation itself.</param>
    /// <param name="diffs">The edits it asks about, which the record's view keeps by the card's `Seq`.</param>
    public RequestCard(Asks asks, AskCard card, bool docked = false, Action? showAsked = null, IReadOnlyList<CallDiff>? diffs = null)
    {
        (this.asks, this.card, this.docked) = (asks, card, docked);
        var about = Parts.Column(10, Head(), Said(card.Title, Face.Strong));
        var controls = Parts.Column(10);
        switch (card.Kind)
        {
            case AskCard.Kinds.Question or AskCard.Kinds.Decision: Question(about, controls); break;
            case AskCard.Kinds.Approval: Approval(about, controls, showAsked, diffs ?? []); break;
            case AskCard.Kinds.Link: Link(about, controls); break;
            case AskCard.Kinds.Form: Form(about, controls); break;
            default: Session(about, controls); break;
        }
        foreach (var (label, value) in card.Facts) about.Children.Add(Said(L.Text($"{label}：{value}"), Face.Note, Theme.Dim));
        controls.Children.Add(OnItsWay());
        Content = Frame(about, controls);
        Parts.Named(this, card.Title);
        Watch(asks, () => settle.ForEach(part => part()), Asks.Drafts, Asks.Sending);
    }

    private static Border Frame(StackPanel about, StackPanel controls) =>
        new() { Child = Parts.Column(10, about, controls), Background = Theme.YouGround, CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };

    private Grid Head()
    {
        var who = asks.Record.Who(card.Member);
        var speaker = Parts.Line(8, new Avatar(asks.Record.Root, who.Person, 20), Parts.Text(who.Person.Name, Face.Note, Theme.Dim));
        if (who.Leads)
            speaker.Children.Add(new Border { Child = Parts.Text(L.Text("负责人"), Face.Fine, Theme.Dim), Background = Theme.Up2, CornerRadius = Radius.Chip, Padding = new(5, 0, 5, 1), VerticalAlignment = VerticalAlignment.Center });
        return Parts.Row(8, 1, speaker, Parts.Text(card.Pill.Text, Face.Note, Theme.You), Parts.Text(Format.Clock(card.At), Face.Fine, Theme.Faint));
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

    /// <summary><paramref name="help"/> shows over <paramref name="control"/> and is read out with it. A control that is off shows no tip of its own, so the tip is on
    /// what holds it.</summary>
    private static UIElement Helped(Control control, string help)
    {
        if (help.Length == 0) return control;
        AutomationProperties.SetHelpText(control, help);
        var holder = new Border { Child = control, Background = Theme.Clear };
        ToolTipService.SetToolTip(holder, help);
        return holder;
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
                button.Content = option != card.Recommend ? words : Parts.Row(7, 0, words, Parts.Text(L.Text("负责人建议"), Face.Fine, Theme.Dim));
                if (option == card.Recommend) AutomationProperties.SetHelpText(button, L.Text("负责人建议"));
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
        if (card.Command.Length > 0) about.Children.Add(Code.Block(card.Command, docked ? double.PositiveInfinity : 240));
        foreach (var diff in diffs) about.Children.Add(Code.Diff(diff, asks.Record.Folder));
        var answers = new Flow { Down = 8 };
        foreach (var action in card.Actions)
        {
            void Choose() => _ = asks.Choose(card, action);
            var button = action.Prominent ? Parts.Primary(action.Label, Choose) : Parts.Plain(action.Label, Choose);
            var key = !docked ? "" : action.Prominent ? L.Text("输入框空着时按 Ctrl+Enter") : action.Deny ? L.Text("输入框空着时按 Ctrl+Backspace") : "";
            answers.Children.Add(Helped(Live(button, () => !action.Disabled), string.Join(L.Text("；"), new[] { action.Help, key }.Where(s => s.Length > 0))));
        }
        if (showAsked is not null)
        {
            var look = Parts.Link(L.Text("在对话里看"), showAsked);
            answers.Children.Add(Helped(look, L.Text("滚到对话里它要批准的那一步")));
        }
        controls.Children.Add(answers);
        Add(controls, string.Join('\n', new[] { card.Impact, card.Always }.Where(s => s.Length > 0)), Face.Note, Theme.Faint);
    }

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
        buttons.Children.Add(Helped(skip, L.Text("跳过，让 Agent 接着干")));
        buttons.Children.Add(Helped(cancel, L.Text("告诉 Agent 取消这次请求")));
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
        if (card.Session.Length == 0) return;
        var open = Parts.Primary(card.Session == "member:lead" ? L.Text("回复") : L.Text("打开会话"), () => asks.Record.OpenSession(card.Session));
        open.HorizontalAlignment = HorizontalAlignment.Left;
        controls.Children.Add(open);
    }
}
