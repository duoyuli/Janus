using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Projects;

/// <summary>Who does it, under the box of the start page: one person said in a line, or the team to change in place, and the way to bring in others.</summary>
internal sealed partial class StartTeam : View
{
    private readonly AppStore store;
    private readonly StartStore start;
    private readonly KeyedPanel head = new() { VerticalAlignment = VerticalAlignment.Center };
    /// <summary>One button for one person and for a team: the list stays open under it while the first others join.</summary>
    private readonly Button add;
    private readonly CrewRows rows;
    private bool? several;

    public StartTeam(AppStore store, StartStore start)
    {
        (this.store, this.start) = (store, start);
        add = AddPeople.Button(store, L.Text("加人"), start.Team);
        rows = new(store, start.Team);
        Content = Parts.Column(8, Parts.Row(12, 0, head, add), rows);
        Watch(start.Team, Draw);
        // Whether others can join whoever does it is the server's to say.
        Watch(start, Draw, nameof(StartStore.Draft));
    }

    /// <summary>Show everyone to pick from, once what was picked before has its place on the page.</summary>
    public void Gather() => DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => new Drawing(this).Do(() =>
    {
        if (!add.IsLoaded) return;
        // Closed, the list gives the focus back to what had it: not to the name it was picked from, which is another button once the team is.
        add.Focus(FocusState.Programmatic);
        AddPeople.Open(store, add, start.Team);
    }));

    private void Draw()
    {
        var who = start.Who;
        var team = who is Who.Preset or Who.Team;
        if (team != several) AddPeople.Call(add, team ? L.Text("加人") : L.Text("拉人一起做"));
        several = team;
        add.Visibility = team || start.Draft?.TakesOthers == true ? Visibility.Visible : Visibility.Collapsed;
        rows.Visibility = team ? Visibility.Visible : Visibility.Collapsed;
        head.Show([team ? Team() : Alone(who)]);
    }

    private Keyed Alone(Who? who)
    {
        var said = who is null ? L.Text("还没有人") : L.Text($"{store.Name(who)} 一个人做，你们直接对话。");
        return new("alone", said, () => Parts.Text(said, Face.Note, Theme.Dim, wrap: true));
    }

    /// <summary>What the team is called and what can be done with it: a preset changed for this once goes back or is saved, a team put together is kept.</summary>
    private Keyed Team()
    {
        var (from, changed, keepable) = (start.From?.Name, start.Altered, start.Keepable);
        return new("team", (from, changed, keepable), () =>
        {
            var name = from is null ? L.Text("临时队伍") : changed ? L.Text($"{from}，这次改过") : from;
            var line = new Flow { Children = { Parts.Heading(Parts.Text(name, Face.Section)) } };
            void Offer(string label, Action act, bool enabled = true)
            {
                var link = Parts.Link(label, act);
                (link.IsEnabled, link.VerticalAlignment) = (enabled, VerticalAlignment.Center);
                line.Children.Add(link);
            }
            if (from is null) Offer(L.Text("存为预设"), start.Keep, keepable);
            if (changed)
            {
                Offer(L.Text("更新预设"), () => _ = start.UpdatePreset(), keepable);
                Offer(L.Text("另存为新预设"), start.Keep, keepable);
                Offer(L.Text("还原"), start.Undo);
            }
            return line;
        });
    }
}
