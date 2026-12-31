using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>One source: its name, what came in (or why it cannot be read, with the way out), its switch, and under them what is set most: how often an account is collected, a folder's tidying. The
/// rest unfolds under the row.</summary>
internal sealed partial class SourceRow : View
{
    private readonly StewardStore store;
    private readonly string id;
    private readonly KeyedPanel parts = new() { Spacing = 8 };

    public SourceRow(StewardStore store, string id)
    {
        (this.store, this.id) = (store, id);
        Content = new Border { Child = parts, Padding = new(8, 10, 8, 12), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) };
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Unfolded), nameof(StewardStore.Aside), nameof(StewardStore.Fresh));
    }

    private void Draw()
    {
        if (store.View is not { } view || view.Sources.FirstOrDefault(s => s.Id == id) is not { } source) return;
        parts.Show(Rows(source, view));
    }

    private IEnumerable<Keyed> Rows(StewardSource s, StewardView view)
    {
        // Only the way to try again waits for a look under way.
        var looking = s.Account?.State == AccountState.Down && view.Look.Busy;
        yield return new("head", (s.Name, s.Line, s.Enabled, s.Account?.State, looking), () => Head(s, looking));
        if (s.Problem is { } problem) yield return new("problem", problem, () => Under(ProblemView.Note(problem, store.Root, here: "stewardSources")));
        if (!s.Enabled) yield break;
        var (open, plan) = (store.Unfolded.Contains(id), view.Plans.FirstOrDefault(p => p.SourceId == id));
        yield return new("options", (s.Account?.Every, s.Tidy, s.Tidying, plan?.Id, open), () => Under(Options(s, plan, open)));
        if (!open) yield break;
        foreach (var part in s.Kind == SourceKind.Sessions ? Records(s) : s.Account is { } account ? new AccountDetails(store, s, account).Rows() : [])
            yield return part with { Make = () => Under(part.Make()) };
    }

    /// <summary>Under the name, past the mark.</summary>
    private static Border Under(UIElement part) => new() { Child = part, Margin = new(30, 0, 0, 0) };

    private Grid Head(StewardSource s, bool looking)
    {
        var line = new Flow { Down = 2 };
        if (s.Line.Length > 0) line.Children.Add(Parts.Text(s.Line, Face.Note, s.Account?.Alert == true ? Theme.You : Theme.Faint, wrap: true));
        if (s.Enabled && Way(s, looking) is { } way) line.Children.Add(way);
        Switch on = null!;
        // Not taken, it goes back.
        on = new(L.Text($"读「{s.Name}」"), s.Enabled, async to => { if (!await store.ChangeSource(id, ("enabled", to))) on.Show(!to); });
        on.VerticalAlignment = VerticalAlignment.Top;
        var more = Menus.More(L.Text($"{s.Name} 的更多操作"), () => Menu(s));
        more.VerticalAlignment = VerticalAlignment.Top;
        return Parts.Row(12, 1, StewardSources.Mark(s.Kind, s.Account?.Preset ?? "", 18), Parts.Column(1, Parts.Text(s.Name, wrap: true), line), on, more);
    }

    /// <summary>What how an account stands calls for.</summary>
    private Button? Way(StewardSource s, bool looking)
    {
        switch (s.Account?.State)
        {
            case AccountState.Login: return StewardParts.Link(s.Account.SignInAgain, L.Text($"{s.Account.SignInAgain}「{s.Name}」"), () => store.ConnectAgain(s, ConnectStep.Login));
            case AccountState.NewTools: return StewardParts.Link(L.Text("看看"), L.Text($"{L.Text("看看")}「{s.Name}」"), () => store.ConnectAgain(s, ConnectStep.Tools));
            case AccountState.Down:
                var again = StewardParts.Link(L.Text("再试一次"), L.Text($"{L.Text("再试一次")}「{s.Name}」"), store.Collect);
                again.IsEnabled = !looking;
                return again;
            default: return null;
        }
    }

    private IEnumerable<MenuFlyoutItemBase> Menu(StewardSource s)
    {
        if (s.Account is not null) yield return Menus.Item(L.Text("重新登录…"), () => _ = store.ConnectAgain(s, ConnectStep.Login));
        if (s.Kind == SourceKind.Folder) yield return Menus.Item(L.Text("在文件资源管理器中显示"), () => store.Root.Services.Effects.Reveal(s.Path));
        yield return Menus.Item(L.Text("移除…"), () => _ = store.Remove(s), destroys: true);
    }

    private Flow Options(StewardSource s, TidyPlan? plan, bool open)
    {
        var options = new Flow();
        if (s.Account?.Every is { } every) options.Children.Add(Often(every, every.Label, s.Name, "every"));
        if (s.Tidy is { } tidy)
        {
            var name = Parts.Text(L.Text("让管家收拾"), Face.Note, Theme.Dim);
            name.VerticalAlignment = VerticalAlignment.Center;
            options.Children.Add(name);
            options.Children.Add(Often(tidy, L.Text("让管家收拾"), s.Name, "tidy"));
            if (plan is not null) options.Children.Add(StewardParts.Link(L.Text("看收拾方案"), L.Text($"{L.Text("看收拾方案")}「{s.Name}」"), () =>
            {
                store.Look(plan);
                return Task.CompletedTask;
            }));
            else if (tidy.Every != Pace.Never)
            {
                var now = StewardParts.Link(s.Tidying.Busy ? s.Tidying.Line : L.Text("现在收拾"), L.Text($"{L.Text("现在收拾")}「{s.Name}」"), () => store.Tidy(id));
                now.IsEnabled = !s.Tidying.Busy;
                ToolTipService.SetToolTip(now, s.Tidying.Line);
                options.Children.Add(now);
            }
        }
        if (s.Kind == SourceKind.Sessions || s.Account is not null)
        {
            var words = s.Kind == SourceKind.Sessions ? L.Text("读哪些目录，存了什么") : L.Text("想收什么，收了什么");
            options.Children.Add(Parts.FoldLine(Parts.Text(words, Face.Note), L.Text($"{words}「{s.Name}」"), open, () => store.Unfold(id, !open)));
        }
        return options;
    }

    private DropDownButton Often(Pace pace, string label, string of, string field)
    {
        var choice = Parts.Choice(pace.Shown, L.Text($"{label}「{of}」"), pace.Choices.Select(c => Parts.Pick(c.Label, c.Id == pace.Every, () => _ = store.ChangeSource(id, (field, c.Id)))));
        ToolTipService.SetToolTip(choice, pace.Note);
        return choice;
    }

    // MARK: Conversations with Agents

    /// <summary>What is read, each to leave out: Janus's own conversations first (one left out can be added back), then the folders of records, and a way to add another account's.</summary>
    private IEnumerable<Keyed> Records(StewardSource s)
    {
        foreach (var own in s.Janus.Where(o => o.On)) yield return new("own " + own.Label, (s.Janus, own), () => Read(own.Label, own.Reads, () => store.ReadOwn(s, own, false)));
        foreach (var folder in s.Folders)
        {
            // One just added shows where it went.
            var fresh = store.Fresh.Contains(folder.Path);
            yield return new("folder " + folder.Path, (s.Folders, fresh), () => new Border
            {
                Child = Read(folder.Agent, Format.Path(folder.Path), () => store.DropRecords(s, folder)), Background = fresh ? Theme.Up2 : Theme.Clear, CornerRadius = Radius.Control,
            });
        }
        yield return new("add records", (s.Janus, s.Folders), () =>
        {
            Button add = null!;
            add = Parts.Plain(L.Text("加一个目录…"), () => _ = StewardParts.Once(add, () => store.AddRecords(s)));
            var ways = new Flow { Children = { add } };
            foreach (var own in s.Janus.Where(o => !o.On)) ways.Children.Add(Parts.Plain(L.Text($"加回「{own.Label}」"), () => _ = store.ReadOwn(s, own, true)));
            return Parts.Column(6, ways, Parts.Text(store.View?.RecordsToPick ?? "", Face.Note, Theme.Faint, wrap: true));
        });
        if (s.Kept is not null) yield return new("kept", null, () => new KeptSessions(store, id));
    }

    private static Grid Read(string name, string detail, Func<Task> leave)
    {
        var of = $"{name} {detail}";
        var stop = StewardParts.Link(L.Text("不再读"), L.Text($"{L.Text("不再读")}「{of}」"), leave);
        ToolTipService.SetToolTip(stop, L.Text("从它收进来的内容一起删掉"));
        return Parts.Row(10, 0, Lines.Two(name, detail), stop);
    }
}
