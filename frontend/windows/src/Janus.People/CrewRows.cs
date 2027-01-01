using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>The people of a team as they are put together: one row each, who leads, how many of each work at once, what an Agent itself is there for, and a way to take each out.</summary>
public sealed partial class CrewRows : View
{
    private readonly AppStore store;
    private readonly CrewDraft draft;
    private readonly KeyedPanel rows = new();
    /// <summary>The fields for what each Agent is there for.</summary>
    private readonly Dictionary<One, TextField> jobs = [];

    public CrewRows(AppStore store, CrewDraft draft)
    {
        (this.store, this.draft) = (store, draft);
        Content = rows;
        Watch(draft, Draw);
        Watch(store, Draw, nameof(AppStore.Setup));
    }

    private void Draw()
    {
        rows.Show([
            .. draft.Rows.Select(r => new Keyed($"{r.Who.What} {r.Who.Id}", r, () => Row(r))),
            .. draft.LeadNote is { } problem ? [new Keyed("lead", problem, () => new Border { Child = Parts.Text(problem, Face.Note, Theme.You, wrap: true), Padding = new(0, 8, 0, 0) })] : Array.Empty<Keyed>(),
        ]);
        // Another team taken in its place may have the same Agent there for something else.
        foreach (var seat in draft.Crew.Seats)
            if (jobs.TryGetValue(seat.Who, out var job)) job.Show(seat.Job);
    }

    private Border Row(CrewDraft.Row r)
    {
        var name = Parts.Text(r.Person.Name, Face.Strong);
        name.Width = 104;
        ToolTipService.SetToolTip(name, r.Person.Name);
        var remove = Parts.Symbol(Icon.Close, L.Text($"移除{r.Person.Name}"), () => draft.Toggle(r.Who), Theme.Faint, 10);
        remove.IsEnabled = r.Removable;
        var row = Parts.Row(10, 2, new Avatar(store, r.Person, 26), name, r.Asks ? Job(r) : Note(r), r.Leads ? Chip(L.Text("负责人")) : null, r.MayLead ? Small(L.Text("设为负责人"), () => draft.Lead(r.Who)) : null,
            r.Clones is { } count ? Clones(r, count) : null, remove);
        (row.Padding, row.MinHeight) = (new(8, 5, 6, 5), 44);
        return new() { Child = row, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
    }

    private static TextBlock Note(CrewDraft.Row r)
    {
        var note = Parts.Text(r.Note, Face.Note, r.Out ? Theme.You : Theme.Dim);
        ToolTipService.SetToolTip(note, r.Note);
        return note;
    }

    /// <summary>Kept by the draft as it is typed, and not part of what the row is drawn from: a letter typed makes nothing anew.</summary>
    private TextField Job(CrewDraft.Row r) => jobs[r.Who] = new(L.Text($"{r.Person.Name}这次负责什么"), draft.Crew.Seats.FirstOrDefault(s => s.Who == r.Who)?.Job ?? "", now => draft.Job(r.Who, now),
        L.Text("这次负责什么？不写就由负责人安排")) { VerticalAlignment = VerticalAlignment.Center };

    /// <summary>How many of someone work at once: a minus, the number, a plus.</summary>
    private StackPanel Clones(CrewDraft.Row r, int count)
    {
        Button Step(string sign, string label, bool enabled, int to)
        {
            var step = Parts.Bare(Parts.Text(sign, Face.Note, Theme.Dim), label, () => draft.Clones(r.Who, to));
            (step.Width, step.Height, step.HorizontalContentAlignment, step.IsEnabled) = (24, 24, HorizontalAlignment.Center, enabled);
            return step;
        }
        var stepper = Parts.Line(2, Step("−", L.Text($"{r.Person.Name}减一个分身"), count > 1, count - 1), Parts.Text($"×{count}", Face.MonoText, Theme.Dim),
            Step("+", L.Text($"{r.Person.Name}加一个分身"), count < r.MostClones, count + 1));
        stepper.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(stepper, L.Text("同时开几个"));
        return stepper;
    }

    private static Button Small(string label, Action click)
    {
        var button = Parts.Bare(Parts.Text(label, Face.Note, Theme.Dim), label, click);
        (button.Padding, button.VerticalAlignment) = (new(6, 3, 6, 4), VerticalAlignment.Center);
        return button;
    }

    private static Border Chip(string text) =>
        new() { Child = Parts.Text(text, Face.Fine, Theme.Dim), Background = Theme.Up2, CornerRadius = Radius.Chip, Padding = new(6, 1, 6, 2), VerticalAlignment = VerticalAlignment.Center };
}

/// <summary>The button that adds people to a team, with everyone to tick in a list under it.</summary>
public static class AddPeople
{
    public static Button Button(AppStore store, string title, CrewDraft draft)
    {
        var button = Parts.Plain(title, () => { });
        Call(button, title);
        button.Click += (_, _) => Open(store, button, draft);
        return button;
    }

    /// <summary>Open that list under <paramref name="under"/>.</summary>
    public static void Open(AppStore store, FrameworkElement under, CrewDraft draft) => Popover.Open(under, 330, close =>
    {
        var search = new CrewSearch(store, draft);
        return new PeopleList(store, search, draft.Toggle, close, draft, search.Turn);
    });

    /// <summary>Give the button another name. It stays the one the list is open under: made anew, the list would close.</summary>
    public static void Call(Button button, string title) => Parts.Named(button, title).Content = Parts.Line(6, Parts.Symbol(Icon.Plus, 12, Theme.Ink), Parts.Text(title));
}
