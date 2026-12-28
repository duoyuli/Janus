using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Session;

/// <summary>Under a conversation: what keeps it, the messages on their way, the field to write in, and the settings and buttons the server offers.</summary>
public sealed partial class ComposerArea : View
{
    private readonly RecordModel run;
    private readonly Conversation talk;
    private readonly ISystemEffects effects;
    private readonly KeyedPanel over = new() { Spacing = 8, Padding = new(16, 0, 16, 0) };
    private readonly KeyedPanel settings = new() { Orientation = Orientation.Horizontal, Spacing = 6 }, buttons = new() { Orientation = Orientation.Horizontal, Spacing = 6 };
    private readonly Composer composer;

    public ComposerArea(RecordModel run, Conversation talk, AppServices services)
    {
        (this.run, this.talk, this.effects) = (run, talk, services.Effects);
        composer = new(Parts.Row(8, 0, settings, buttons), 40, services.Effects, t => talk.Draft = t, images => talk.Images = images, () => _ = run.Send(talk), () => services.SendKey, Took);
        var column = Parts.Column(8, over, new SuggestionsView(talk), composer);
        (column.MaxWidth, column.Padding) = (Transcript.Wide + 48, new(8, 6, 8, 14));
        Content = column;
        Watch(talk, Draw, nameof(Conversation.Rows));
        Watch(talk, DrawDraft, nameof(Conversation.Draft), nameof(Conversation.Images));
        Watch(talk.Suggestions, DrawDraft);
        Watch(talk, ShowAsked, nameof(Conversation.Asked));
        composer.Loaded += (_, _) => composer.TakeFocus();
    }

    private SessionView Session => talk.Session;

    private void Draw()
    {
        var waiting = Session.Requests;
        over.Show([
            .. run.View is { Status: "failed", Problem: { } problem } ? [new Keyed("problem", problem, () => ProblemView.Note(run.Owner == Owner.Solo ? problem with { Context = L.Text("会话已结束") } : problem, run.Root))] : Array.Empty<Keyed>(),
            .. waiting > 0 ? [new Keyed("requests", waiting, () => Slab(Parts.Text(L.Text($"有 {waiting} 个请求在等你"), Face.Strong, Theme.You, wrap: true), Parts.Text(L.Text("Windows 版还不能在这里处理请求。"), Face.Note, Theme.Dim, wrap: true)))] : Array.Empty<Keyed>(),
            .. Session.Pending.Select(p => new Keyed($"sent {p.Id}", p, () => Parts.Row(8, 1, Parts.Text(p.Label, Face.Note, p.Tone.Brush()), Parts.Text(p.Text, Face.Note, Theme.Dim)))),
        ]);
        over.Visibility = over.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        var mode = Session.Mode;
        composer.Takes = mode.Enabled;
        var ready = run.Live && Session.ControlsState == SessionView.Settings.Ready;
        // The field says it already once the session is over.
        var state = mode.State == mode.Placeholder ? "" : mode.State;
        settings.Show([
            .. (Session.ControlsState == SessionView.Settings.Hidden ? [] : Session.Controls).Select(c => new Keyed($"control {c.Id}", (c, ready), () => ControlMenu.Make(c, ready, v => _ = run.Pick(talk, c, v)))),
            .. state.Length > 0 ? [new Keyed("state", (state, mode.Tone), () => Parts.Text(state, Face.Note, mode.Tone is Tone.Red or Tone.Amber ? Theme.You : Theme.Faint))] : Array.Empty<Keyed>(),
        ]);
        buttons.Show(mode.Buttons.Select(b => new Keyed($"{b.Act}", b, () => b.Primary ? Parts.Primary(b.Label, () => _ = run.Send(talk)) : Parts.Plain(b.Label, () => Do(b.Act)))));
        DrawDraft();
    }

    private void DrawDraft()
    {
        composer.Show(talk.Draft);
        composer.Images = talk.Images;
        composer.Hint = talk.CanTakeBack ? L.Text($"{Session.Mode.Placeholder} · Esc 撤回上一条") : Session.Mode.Placeholder;
        var offered = talk.Suggestions.Now;
        composer.Goes(talk.Draft, offered?.Ghost);
        for (var i = 0; i < Session.Mode.Buttons.Count && i < buttons.Children.Count; i++)
            if (Session.Mode.Buttons[i].Primary) ((Button)buttons.Children[i]).IsEnabled = !talk.Empty && offered?.Blocked is null;
    }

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

    private static Border Slab(params ReadOnlySpan<UIElement?> parts) =>
        new() { Child = Parts.Column(4, parts), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 12, 16, 12) };
}
