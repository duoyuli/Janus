using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Janus.Steward;

/// <summary>跟进: the open follow-ups, the due ones first, then those settled lately. 「选择」 turns the rows into ones to pick, to ignore or delete together (<see cref="PickBar"/>).</summary>
internal sealed partial class StewardFollowUps : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel rows = new() { First = StewardPanel.InView };

    public StewardFollowUps(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Picking));
    }

    private const string PickPart = "pick";
    private bool picking;

    private void Draw()
    {
        if (store.View?.FollowUps is not { } view) return;
        rows.Show(Rows(view));
        if (picking == store.Picking is not null) return;
        picking = !picking;
        rows.UpdateLayout();
        // From the button just gone the keyboard goes to the first row, not into a field where Ctrl+A is for its text; and back once they are picked, unless the person writes meanwhile.
        if (picking)
        {
            if (view.Open.Concat(view.Settled).FirstOrDefault() is { } first) FollowUpPick.Box(rows.Of(FollowUpPick.Key(first)))?.Focus(FocusState.Programmatic);
        }
        else if (XamlRoot is { } at && FocusManager.GetFocusedElement(at) is not TextBox && rows.Of("open") is { } title)
            (title.Descendant<Button>(b => AutomationProperties.GetAutomationId(b) == PickPart) ?? title.Descendant<Button>(_ => true))?.Focus(FocusState.Programmatic);
    }

    private Button? PickAll(Many<FollowUp> part)
    {
        if (part.Count == 0) return null;
        return KeyedPanel.Renamed(Parts.Link(store.Picking?.All([.. part.Select(f => f.Id)]) is true ? L.Text("取消全选") : L.Text($"全选 {part.Count} 条"), () => store.TurnAll(part)), "pick-all");
    }

    private Button? Pick(FollowUps view)
    {
        if (view.Open.Count + view.Settled.Count == 0) return null;
        var pick = KeyedPanel.Renamed(Parts.Plain(L.Text("选择"), store.Pick), PickPart);
        (pick.FontSize, pick.Padding) = (Face.Note.Size, new(10, 2, 10, 3));
        ToolTipService.SetToolTip(pick, L.Text("选几条，一起忽略或删除"));
        return pick;
    }

    private IEnumerable<Keyed> Rows(FollowUps view)
    {
        var picks = store.Picking;
        yield return new("open", (view.Note, view.Open.Count, view.Settled.Count, picks is null, picks?.All([.. view.Open.Select(f => f.Id)])), () =>
            Lines.Title(L.Text("要跟进的"), action: Parts.Line(6, Parts.HowItWorks(L.Text("跟进"), view.Note), picks is null ? Pick(view) : PickAll(view.Open))));
        if (view.Open.Count == 0) yield return new("none", view.Line, () => Parts.Empty(view.Line));
        foreach (var f in view.Open) yield return picks is null ? Row(store, f) : FollowUpPick.Row(store, f, picks.Ids.Contains(f.Id));
        if (view.Settled.Count == 0) yield break;
        yield return new("settled", (view.Settled.Count, picks is null, picks?.All([.. view.Settled.Select(f => f.Id)])), () =>
        {
            var title = Lines.Title(L.Text("处理过的"), action: picks is null ? null : PickAll(view.Settled));
            title.Margin = new(0, 26, 0, 6);
            ToolTipService.SetToolTip(title, L.Text("最近 30 天完成、忽略的，和管家关掉的"));
            return title;
        });
        foreach (var f in view.Settled) yield return picks is null ? Row(store, f) : FollowUpPick.Row(store, f, picks.Ids.Contains(f.Id));
    }

    /// <summary>One follow-up: a box to tick it off, what it is and when it is due; until it went out a way to pass it on, after that how that stands. A settled one says how it was settled, and can
    /// be opened again.</summary>
    public static Keyed Row(StewardStore store, FollowUp f) => new("follow-up " + f.Id, f, () =>
    {
        var open = f.State == FollowUpState.Open;
        var words = StewardParts.Readable(f.Text, color: open ? null : Theme.Faint);
        if (f.State == FollowUpState.Done) StewardParts.Struck(words);
        var act = open ? L.Text("做完了") : L.Text("重新打开");
        var box = StewardParts.Box(L.Text($"{act}：{f.Text}"), !open, done => store.Mark(f, done ? FollowUpState.Done : FollowUpState.Open));
        ToolTipService.SetToolTip(box, act);
        FrameworkElement? sent = null, send = null;
        if (open && f.Sent is var (to, line, record))
        {
            sent = Parts.Named(Parts.Link(line, () => store.Open(record)), L.Text($"{record.Open}：{to}"));
            ToolTipService.SetToolTip(sent, L.Text($"{record.Open}：{to}"));
        }
        if (open && f.Sendable) send = Parts.Named(Parts.Plain(L.Text("交给…"), () => store.PassOn(f)), L.Text($"{L.Text("交给…")}「{f.Text}」"));
        var end = Parts.Line(4, sent, send);
        foreach (var part in new[] { sent, send })
            if (part is not null) part.VerticalAlignment = VerticalAlignment.Center;
        return Menus.Row(Lines.Line(box, Parts.Column(2, words, About(store, f)), end), L.Text($"{f.Text} 的更多操作"), () => Menu(store, f));
    });

    /// <summary>How it was settled, or when it is due and what it hangs on. Without <paramref name="store"/> nothing in it can be pressed.</summary>
    /// <param name="quiet">What it is written in.</param>
    internal static UIElement? About(StewardStore? store, FollowUp f, Brush? quiet = null)
    {
        quiet ??= Theme.Faint;
        if (f.Closed is { } closed) return Parts.Text(closed, Face.Note, quiet, wrap: true);
        if (f.Due is null && f.About.Count == 0 && f.Page is null) return null;
        var facts = new Flow { Down = 2 };
        if (f.Due is { } due) facts.Children.Add(Parts.Text(due, Face.Note, f.Overdue ? Theme.You : quiet));
        foreach (var fact in f.About) facts.Children.Add(Parts.Text(fact, Face.Note, quiet));
        if (f.Page is { } page) facts.Children.Add(store is null ? Parts.Text(page, Face.Note, quiet) : StewardParts.Page(store.Wiki, new(page, page)));
        return facts;
    }

    private static IEnumerable<MenuFlyoutItemBase> Menu(StewardStore store, FollowUp f)
    {
        if (f.State == FollowUpState.Open) yield return Menus.Item(L.Text("忽略"), () => _ = store.Settle([f], SettleAs.Dismissed));
        yield return Menus.Item(L.Text("删除"), () => _ = store.Settle([f], SettleAs.Deleted), destroys: true);
    }
}

/// <summary>「交给谁做」: what is to be done, written by Janus from the follow-up, the project and who does it.</summary>
public sealed partial class FollowUpForm : SheetFrame
{
    private readonly StewardStore store;
    private readonly FollowUpSend send;
    private readonly KeyedPanel where = new() { Spacing = 16 };

    public FollowUpForm(StewardStore store, FollowUpSend send) : base(store.Root, L.Text("交给谁做"), L.Text("派出"), send.Send)
    {
        (this.store, this.send) = (store, send);
        Form = Parts.Column(16, Parts.FormField(L.Text("要做的事"), new TextField(L.Text("要做的事"), send.Goal, t => send.Goal = t, lines: 110)), where);
        Watch(send, Draw);
        Watch(store.Root, Draw, nameof(AppStore.Setup));
    }

    private void Draw()
    {
        var (project, who) = (send.To.Project, send.To.Who);
        Many<Option> places = [.. (store.Root.Setup?.Projects ?? []).Select(p => new Option(p.Id, p.Name, Format.Path(p.Path), Place: true)), new("", store.Place(null), L.Text("不放进任何项目"))];
        where.Show([
            new("where", (places, project), () => Parts.FormField(L.Text("在哪个项目"), new ChoiceField(L.Text("在哪个项目"), places, project ?? "", id => send.Move(id.Length == 0 ? null : id), project ?? ""))),
            new("who", (project is null, who), () => Parts.FormField(L.Text("谁来做"), new WhoField(store.Root, L.Text("谁来做"), who, to => send.Who = to, teams: project is not null))),
        ]);
        (Blocked, Dirty) = (send.Missing, send.Dirty);
    }
}
