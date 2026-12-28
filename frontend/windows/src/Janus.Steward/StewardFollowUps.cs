using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>跟进: the open follow-ups, the due ones first, then those settled lately.</summary>
internal sealed partial class StewardFollowUps : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel rows = new();

    public StewardFollowUps(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View?.FollowUps is { } view) rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Rows(FollowUps view)
    {
        yield return new("open", view.Note, () => Lines.Title(L.Text("要跟进的"), action: Parts.HowItWorks(L.Text("跟进"), view.Note)));
        if (view.Open.Count == 0) yield return new("none", view.Line, () => Parts.Empty(view.Line));
        foreach (var f in view.Open) yield return Row(store, f);
        if (view.Settled.Count == 0) yield break;
        yield return new("settled", null, () =>
        {
            var title = Lines.Title(L.Text("处理过的"));
            title.Margin = new(0, 26, 0, 6);
            ToolTipService.SetToolTip(title, L.Text("最近 30 天完成、撤销的，和管家关掉的"));
            return title;
        });
        foreach (var f in view.Settled) yield return Row(store, f);
    }

    /// <summary>One follow-up: a box to tick it off, what it is and when it is due; until it went out a way to pass it on, after that how that stands. A settled one says how it was settled, and can
    /// be opened again.</summary>
    public static Keyed Row(StewardStore store, FollowUp f) => new("follow-up " + f.Id, f, () =>
    {
        var open = f.State == FollowUpState.Open;
        var words = StewardParts.Readable(f.Text, color: open ? null : Theme.Faint);
        if (f.State == FollowUpState.Done) StewardParts.Struck(words);
        var act = open ? L.Text("做完了") : L.Text("重新打开");
        var box = Parts.Named(new CheckBox { IsChecked = !open, MinWidth = 0, MinHeight = 0, Padding = new(0), VerticalAlignment = VerticalAlignment.Top }, L.Text($"{act}：{f.Text}"));
        ToolTipService.SetToolTip(box, act);
        box.Click += async (_, _) =>
        {
            box.IsEnabled = false;
            // Not taken, it stands as it was; taken, another row is in its place.
            if (!await store.Mark(f, open ? FollowUpState.Done : FollowUpState.Open)) box.IsChecked = !open;
            box.IsEnabled = true;
        };
        FrameworkElement? sent = null, send = null;
        if (open && f.Sent is var (to, line, record))
        {
            sent = Parts.Named(Parts.Link(line, () => store.Open(record)), L.Text($"{record.Open}：{to}"));
            ToolTipService.SetToolTip(sent, L.Text($"{record.Open}：{to}"));
        }
        if (open && f.Sendable) send = Parts.Named(Parts.Plain(L.Text("交给…"), () => store.PassOn(f)), $"{L.Text("交给…")} {f.Text}");
        var end = Parts.Line(4, sent, send);
        foreach (var part in new[] { sent, send })
            if (part is not null) part.VerticalAlignment = VerticalAlignment.Center;
        return Menus.Row(Lines.Line(box, Parts.Column(2, words, About(f)), end), L.Text($"{f.Text} 的更多操作"), () => Menu(store, f));
    });

    private static UIElement? About(FollowUp f)
    {
        if (f.Closed is { } closed) return Parts.Text(closed, Face.Note, Theme.Faint, wrap: true);
        if (f.Due is null && f.About.Count == 0) return null;
        var facts = new Flow { Down = 2 };
        if (f.Due is { } due) facts.Children.Add(Parts.Text(due, Face.Note, f.Overdue ? Theme.You : Theme.Faint));
        foreach (var fact in f.About) facts.Children.Add(Parts.Text(fact, Face.Note, Theme.Faint));
        return facts;
    }

    private static IEnumerable<MenuFlyoutItemBase> Menu(StewardStore store, FollowUp f)
    {
        if (f.State == FollowUpState.Open) yield return Menus.Item(L.Text("不算跟进，以后不再记"), () => _ = store.Mark(f, FollowUpState.Dismissed));
        yield return Menus.Item(L.Text("删除"), () => _ = store.Drop(f), destroys: true);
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
        Many<Option> places = [.. (store.Root.Setup?.Projects ?? []).Select(p => new Option(p.Id, p.Name, Format.Tilde(p.Path))), new("", store.Place(null), L.Text("不放进任何项目"))];
        where.Show([
            new("where", (places, project), () => Parts.FormField(L.Text("在哪个项目"), new ChoiceField(L.Text("在哪个项目"), places, project ?? "", id => send.Move(id.Length == 0 ? null : id), project ?? ""))),
            new("who", (project is null, who), () => Parts.FormField(L.Text("谁来做"), new WhoField(store.Root, L.Text("谁来做"), who, to => send.Who = to, teams: project is not null))),
        ]);
        (Blocked, Dirty) = (send.Missing, send.Dirty);
    }
}
