using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Session;

/// <summary>Under a conversation: what keeps it, the messages on their way, the field to write in, and the settings and buttons the server offers.</summary>
public sealed partial class ComposerArea : View
{
    private readonly RecordModel run;
    private readonly Conversation talk;
    private readonly ISystemEffects effects;
    private readonly Func<SendKey> sendKey;
    /// <summary>What the agent waits on, right above where the person answers. A long one scrolls in its place and does not push the conversation out of the window.</summary>
    private readonly KeyedPanel asked = new() { Spacing = 8, Padding = new(16, 0, 16, 0), Rests = true };
    private readonly ScrollViewer dock;
    /// <summary>All of it, which scrolls as one where the conversation is lower than it is, as in a panel of a small or enlarged window.</summary>
    private readonly ScrollViewer whole;
    private readonly KeyedPanel over = new() { Spacing = 8, Padding = new(16, 0, 16, 0) };
    /// <summary>The messages on their way. Many of them scroll in their place.</summary>
    private readonly KeyedPanel pending = new() { Spacing = 4, Padding = new(16, 0, 16, 0) };
    private readonly ScrollViewer tray;
    /// <summary>What a chat's copy of the repository still has, and the way to it.</summary>
    private readonly KeyedPanel left = new() { Padding = new(16, 0, 16, 0) };
    private readonly KeyedPanel settings = new() { Orientation = Orientation.Horizontal, Spacing = 6 }, buttons = new() { Orientation = Orientation.Horizontal, Spacing = 6 };
    /// <summary>Who hears what is written, or how the session stands: what the settings and the buttons leave room for.</summary>
    private readonly TextBlock said = Parts.Text("", Face.Note, Theme.Faint);
    private readonly Func<string?>? note;
    /// <summary>The settings, which move sideways where even so there is no room for them, and what is said after them. The buttons stay in view.</summary>
    private readonly ScrollView across;
    private readonly Grid foot;
    /// <summary>The context shows as its ring alone: with its numbers the settings are wider than their row.</summary>
    private bool narrow;
    private readonly Composer composer;
    /// <summary>The button that sends, and what holds it: one that is off has no tip of its own.</summary>
    private (Button Button, Grid Held)? send;
    private int called;
    private bool planOpen;

    public ComposerArea(RecordModel run, Conversation talk, AppServices services, bool focus = true, Func<string?>? note = null)
    {
        (this.run, this.talk, effects, sendKey, this.note) = (run, talk, services.Effects, () => services.SendKey, note);
        across = new Sideways(settings).View;
        foot = Parts.Row(8, 1, across, said);
        foot.SizeChanged += (_, e) => { if (e.NewSize.Width != e.PreviousSize.Width) FitSettings(); };
        composer = new(Parts.Row(8, 0, foot, buttons), 40, services.Effects, t => talk.Draft = t, images => talk.Images = images, () => _ = run.Send(talk), sendKey, Took, deny => run.AnswerDocked(talk, deny));
        dock = new() { Content = asked };
        asked.SizeChanged += (_, _) => FitDock();
        tray = new() { Content = pending, MaxHeight = 96 };
        var column = Parts.Column(8, dock, over, tray, left, new SuggestionsView(talk), composer);
        column.Padding = new(8, 6, 8, 14);
        Content = whole = new() { Content = Parts.Middle(column, Transcript.Wide + 48) };
        Watch(talk, Draw, nameof(Conversation.Rows), nameof(Conversation.Waiting));
        Watch(run, Draw, nameof(RecordModel.Live), nameof(RecordModel.View));
        Watch(talk, DrawDraft, nameof(Conversation.Draft), nameof(Conversation.Images));
        Watch(talk.Suggestions, DrawDraft);
        Watch(talk, ShowAsked, nameof(Conversation.Asked));
        if (focus) composer.Loaded += (_, _) => composer.TakeFocus();
        Watch(talk, () => { if (called != talk.Called) composer.TakeFocus(); called = talk.Called; }, nameof(Conversation.Called));
    }

    private SessionView Session => talk.Session;

    /// <summary>How tall the conversation is with it: what is over the field leaves the conversation a part of it.</summary>
    public double Room
    {
        private get;
        set
        {
            field = value;
            whole.MaxHeight = value;
            FitDock();
        }
    }

    /// <summary>Again as what waits there changes its height.</summary>
    private void FitDock()
    {
        var card = asked.Children.OfType<RequestCard>().FirstOrDefault();
        var room = DockRoom.Of(Room, card?.Least(Room) ?? 0, asked.ActualHeight - (card?.ActualHeight ?? 0));
        dock.MaxHeight = room.Dock;
        card?.Fit(room.Card);
    }

    private void Draw()
    {
        asked.Show([
            .. talk == run.Lead ? Stops.Of(run) : [],
            // What it handed out asks whether this one is held or not.
            .. run.Live || talk.Waiting.All(w => w.Card.Of is not null) ? Requests() : [],
        ]);
        dock.Visibility = asked.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        over.Show([
            .. Session.PlanLeft ? [new Keyed("plan", (Session.Plan, planOpen), () => PlanStrip.Make(Session.Plan, planOpen, () =>
            {
                planOpen = !planOpen;
                Draw();
            }))] : Array.Empty<Keyed>(),
        ]);
        over.Visibility = over.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        pending.Show(Session.Pending.Select(p => new Keyed(p.Id, p, () => Sent(p))));
        tray.Visibility = pending.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        left.Show(talk == run.Lead && run.View.LeftInCopy is { } files ? [new("copy", files, () => InCopy(files))] : []);
        left.Visibility = left.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(tray, L.Text($"待发送 {Session.Pending.Count}"));
        var mode = Session.Mode;
        composer.Takes = mode.Enabled;
        DrawSettings();
        buttons.Show(mode.Buttons.Select(b => new Keyed($"{b.Act}", b, () => b.Primary ? Sends(b.Label) : Parts.Plain(b.Label, () => Do(b.Act)))));
        FitSettings();
        DrawDraft();
    }

    /// <summary>The settings as whole as the row has room for.</summary>
    private void FitSettings()
    {
        if (foot.ActualWidth <= 0) return;
        across.MaxWidth = foot.ActualWidth;
        foreach (var ring in new[] { false, true })
        {
            if (narrow != ring)
            {
                narrow = ring;
                DrawSettings();
            }
            settings.Measure(new(double.PositiveInfinity, double.PositiveInfinity));
            if (settings.DesiredSize.Width <= foot.ActualWidth) return;
        }
    }

    private void DrawSettings()
    {
        var mode = Session.Mode;
        var ready = run.Live && Session.ControlsState == SessionView.Settings.Ready;
        var waits = mode.Tone is Tone.Red or Tone.Amber;
        var words = mode.Enabled && !waits && note?.Invoke() is { } hears ? hears : mode.State;
        // The field says it already once the session is over.
        said.Text = words == mode.Placeholder ? "" : words;
        said.Foreground = waits ? Theme.You : Theme.Faint;
        ToolTipService.SetToolTip(said, said.Text.Length > 0 ? said.Text : null);
        settings.Show([
            .. (Session.ControlsState == SessionView.Settings.Hidden ? [] : Session.Controls).Select(c => new Keyed($"control {c.Id}", (c, ready), () => ControlMenu.Make(c, ready, v => _ = run.Pick(talk, c, v)))),
            .. Session.Context is { } context ? [new Keyed("context", (context, narrow), () => ContextMeter.Make(context, narrow))] : Array.Empty<Keyed>(),
        ]);
    }

    private Grid InCopy(string files)
    {
        var line = Parts.Row(6, 1, Parts.Symbol(Icon.Copy, 12, Theme.Dim), Parts.Text(files, Face.Note, Theme.Dim), Parts.Link(L.Text("看改动"), () => run.ShowChanges()));
        line.HorizontalAlignment = HorizontalAlignment.Left;
        return line;
    }

    /// <summary>The first two lines of a message: a long one does not take the room of the conversation.</summary>
    private static TextBlock Two(string text)
    {
        var words = Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
        (words.MaxLines, words.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        return words;
    }

    /// <summary>One at a time, with the way to the others.</summary>
    private IEnumerable<Keyed> Requests()
    {
        var (all, at) = (talk.Waiting, talk.Showing);
        if (all.Count == 0) yield break;
        if (all.Count > 1)
            yield return new("pager", (at, all.Count), () =>
            {
                Button Turn(Icon icon, string label, int to)
                {
                    var button = Parts.Symbol(icon, label, () => talk.Turn(to), size: 11);
                    button.IsEnabled = to >= 0 && to < all.Count;
                    return button;
                }
                return Parts.Line(4, Turn(Icon.ChevronLeft, L.Text("上一个请求"), at - 1), Parts.Text(L.Text($"{at + 1} / {all.Count} 个请求"), Face.Note, Theme.Dim), Turn(Icon.ChevronRight, L.Text("下一个请求"), at + 1));
            });
        var (card, row) = all[at];
        var diffs = run.View.Diffs(card);
        yield return new($"ask {card.Key}", (card, row, diffs), () => new RequestCard(run.Asks, card, docked: true, row is { } id ? () => talk.Show(id) : null, diffs) { Reflowed = FitDock });
    }

    private void DrawDraft()
    {
        composer.Show(talk.Draft);
        composer.Images = talk.Images;
        composer.Hint = talk.CanTakeBack ? L.Text($"{Session.Mode.Placeholder} · Esc 撤回上一条") : Session.Mode.Placeholder;
        var offered = talk.Suggestions.Now;
        composer.Goes(talk.Draft, offered?.Ghost);
        if (send is not { } go || Session.Mode.Buttons.FirstOrDefault(b => b.Primary) is not { } primary) return;
        go.Button.IsEnabled = !talk.Empty && offered?.Blocked is null;
        ToolTipService.SetToolTip(go.Held, offered?.Blocked ?? (talk.Empty ? L.Text("写点什么，或者贴张图") : $"{primary.Label} ({(sendKey() == SendKey.Enter ? "Enter" : "Ctrl+Enter")})"));
    }

    private Grid Sends(string label)
    {
        var button = Parts.Primary(label, () => _ = run.Send(talk));
        send = (button, new() { Background = Theme.Clear, Children = { button } });
        return send.Value.Held;
    }

    /// <summary>A message on its way: how it stands, and the first of what it says.</summary>
    private static Grid Sent(Pending message) =>
        Parts.Row(8, 1, Parts.Line(8, message.Moving ? Parts.Turning(12) : null, Parts.Text(message.Label, Face.Note, message.Tone is Tone.Red or Tone.Amber ? Theme.You : Theme.Faint)), Two(message.Text));

    /// <summary>What the person asked Janus for with a command of its own.</summary>
    private void ShowAsked()
    {
        if (talk.Asked is not { } command || !composer.IsLoaded) return;
        Popover.Open(composer, ResourcesView.Wide, close => new ResourcesView(run, talk, command, close), over: true, closed: () => talk.Asked = null);
    }

    /// <summary>What is offered takes the keys while it is open; then Esc takes the last message back.</summary>
    private bool Took(VirtualKey key)
    {
        var (list, rows) = (talk.Suggestions, talk.Suggestions.Rows);
        if (rows.Count == 0) return key == VirtualKey.Escape && run.TakeBack(talk);
        if (Composer.Held(VirtualKey.Shift) || Composer.Held(VirtualKey.Control)) return false;
        switch (key)
        {
            case VirtualKey.Up: list.Move(-1); return true;
            case VirtualKey.Down: list.Move(1); return true;
            case VirtualKey.Tab or VirtualKey.Enter: RecordModel.Take(talk, rows[list.Index]); return true;
            case VirtualKey.Escape: list.Close(); return true;
            default: return false;
        }
    }

    private async void Do(Mode.Act act)
    {
        if (act == Mode.Act.Finish && !await effects.Ask(new(L.Text("用当前产出完成这个子任务？"), L.Text("子任务里已有的改动会照常记录成 diff。"), L.Text("完成")))) return;
        if (act == Mode.Act.Message) await run.Send(talk);
        else await run.Do(talk, act);
    }
}
