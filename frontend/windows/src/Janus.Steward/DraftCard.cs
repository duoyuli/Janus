using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>A goal the steward drafted, waiting in the conversation for the person's go: what it is, a sentence that says where (changed in place) and who, and the person's own words, which go with it as
/// they are. In a project it is for 接口人, in none for an Agent the person can change.</summary>
internal sealed partial class DraftCard : View
{
    private readonly StewardStore store;
    private readonly string id;
    private readonly KeyedPanel parts = new() { Spacing = 8 };
    private readonly Border card;
    private readonly Button send, write, decline;
    private bool busy;

    public DraftCard(StewardStore store, StewardDraft draft)
    {
        (this.store, id) = (store, draft.Id);
        send = Parts.Primary(L.Text("派出"), () => Do(store.Dispatch));
        write = Parts.Plain(L.Text("改目标"), () => store.WriteGoal(id, !store.Writing.Contains(id)));
        decline = Parts.Plain(L.Text("不用了"), () => Do(store.Decline));
        var acts = Parts.Line(8, send, write, decline);
        acts.Margin = new(0, 6, 0, 0);
        card = new() { Child = Parts.Column(8, parts, acts), Background = Theme.Up, BorderBrush = Theme.Clear, BorderThickness = new(2), CornerRadius = Radius.Box, Padding = new(16, 14, 16, 14) };
        Content = Parts.Named(card, L.Text($"草稿 #{draft.Code}"));
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Changes), nameof(StewardStore.Writing));
        Watch(store.Root, Draw, nameof(AppStore.Setup));
        Watch(store, Seek, nameof(StewardStore.Sought));
    }

    /// <summary>As last read; null once it went.</summary>
    private StewardDraft? Draft => store.View?.Handoffs.Drafts.FirstOrDefault(d => d.Id == id);

    private void Draw()
    {
        if (Draft is not { } draft) return;
        var (to, writing) = (store.Choice(draft), store.Writing.Contains(id));
        var about = string.Join(L.Text("，"), new[] { L.Text($"草稿 #{draft.Code}"), draft.At, draft.Hint }.Where(s => s.Length > 0));
        var (place, who) = (store.Place(to.Project, draft.ProjectName), to.Who is { } picked ? store.Root.Name(picked) : draft.WhoName);
        Many<(string, string)> places = [.. (store.Root.Setup?.Projects ?? []).Select(p => (p.Id, p.Name))];
        parts.Show([
            new("about", about, () => Parts.Text(about, Face.Note, Theme.Faint, wrap: true)),
            // The field stays while it is written in.
            writing ? new("writing", null, () => new TextField(L.Text("要做的事"), to.Goal, Write, lines: 72)) : new("goal", (to.Goal, draft.Title), () => Goal(draft, to.Goal)),
            new("sentence", (places, to.Project, to.Who, place, who), () => Sentence(draft, to, place, who)),
            .. to.Project is not null && store.View?.Handoffs.LiaisonProblem is { } problem ? new[] { new Keyed("problem", problem, () => Parts.Text(problem, Face.Note, Theme.You, wrap: true)) } : [],
            new("words", (draft.Words, draft.Context), () => Parts.Facts((L.Text("你的原话"), Said(draft.Words)), (L.Text("管家补充"), Said(draft.Context)))),
        ]);
        var says = !string.IsNullOrWhiteSpace(to.Goal);
        (send.IsEnabled, write.IsEnabled, decline.IsEnabled) = (says && !busy, says && !busy, !busy);
        write.Content = writing ? L.Text("改好了") : L.Text("改目标");
        Parts.Named(write, (string)write.Content);
    }

    private void Write(string goal)
    {
        if (Draft is { } draft) store.Choose(draft, store.Choice(draft) with { Goal = goal });
    }

    private static TextBlock? Said(string words) => words.Length == 0 ? null : StewardParts.Readable(words);

    /// <summary>The goal in full: under its title when the steward wrote more than that.</summary>
    private static StackPanel Goal(StewardDraft draft, string goal) => goal == draft.Written.Goal && goal != draft.Title
        ? Parts.Column(4, Parts.Text(draft.Title, Face.Heading, wrap: true), StewardParts.Readable(goal)) : Parts.Column(0, StewardParts.Readable(goal, Face.Heading));

    private Flow Sentence(StewardDraft draft, Handoff to, string place, string who)
    {
        var (where, person) = (WorkSentence.Where, WorkSentence.Person);
        var line = to.Project is not null ? L.Text($"在 {where} 里，交给 {person}") : L.Text($"开一个 {where}，和 {person} 聊");
        return WorkSentence.Of(line, Face.Section, () => WorkSentence.Place(place, Face.Section, Places(draft, to)),
            () => to.Project is not null ? WorkSentence.Settled(who, Face.Section)
                : WorkSentence.Agent(store.Root, who, Face.Section, (to.Who as Who.Single)?.One, one => store.Choose(draft, store.Choice(draft) with { Who = new Who.Single(one) })));
    }

    /// <summary>Every project, those the steward may not start work in too: here the person decides.</summary>
    private IEnumerable<MenuFlyoutItemBase> Places(StewardDraft draft, Handoff to)
    {
        MenuFlyoutItem Pick(string name, string? project) =>
            Parts.Pick(name, to.Project == project, () => store.Choose(draft, store.Choice(draft) with { Project = project, Who = store.WhoIn(project, store.Choice(draft).Who) }));
        var projects = store.Root.Setup?.Projects ?? [];
        foreach (var p in projects) yield return Pick(p.Name, p.Id);
        if (projects.Count > 0) yield return new MenuFlyoutSeparator();
        yield return Pick(store.Place(null), null);
    }

    private async void Do(Func<StewardDraft, Task> run)
    {
        if (busy || Draft is not { } draft) return;
        busy = true;
        Draw();
        try { await run(draft); }
        finally
        {
            busy = false;
            Draw();
        }
    }

    /// <summary>The person was taken here: it comes into view, with a line round it for a moment.</summary>
    private async void Seek()
    {
        if (!IsLoaded || store.Sought != id) return;
        card.BorderBrush = Theme.Ink;
        StartBringIntoView(new() { VerticalAlignmentRatio = 0.5 });
        await Task.Delay(1200);
        card.BorderBrush = Theme.Clear;
        store.Found(id);
    }
}
