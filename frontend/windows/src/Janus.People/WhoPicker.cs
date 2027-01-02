using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>A first choice of its own in a list of people, such as 「跟着项目默认的 Agent」: nobody.</summary>
public sealed record Nobody(string Title, string Detail);

/// <summary>Who a piece of work goes to, picked in a popover: a preset, a team put together on the spot where that is offered, or one person.</summary>
public static class WhoPicker
{
    /// <summary>Open the list under <paramref name="under"/>. It closes once someone is picked.</summary>
    /// <param name="teams">Teams are offered: not where only one person will do (a temporary chat).</param>
    /// <param name="pick">Given null for <paramref name="none"/>.</param>
    /// <param name="gather">Starts a team put together for this once; null where that is not offered.</param>
    public static void Open(AppStore store, FrameworkElement under, Who? who, bool teams, Action<Who?> pick, Action? gather = null, Nobody? none = null)
    {
        // The team's own list opens once this one is gone: closing gives the focus back to what it was opened from, and would take it from the other.
        var gathers = false;
        Popover.Open(under, 340, close => List(store, who, teams, pick, gather is null ? null : () => gathers = true, none, close), closed: () => { if (gathers) gather?.Invoke(); });
    }

    /// <summary>The Agents, after the teams kept where <paramref name="teams"/>: whom a piece of work can be given to by name.</summary>
    public static void OpenNamed(AppStore store, FrameworkElement under, Who? who, bool teams, Action<Who> pick) => Popover.Open(under, 340, close =>
    {
        void Take(Who to)
        {
            close();
            pick(to);
        }
        var column = Parts.Column(0);
        if (teams && store.Setup?.Presets is { Count: > 0 } presets)
        {
            column.Children.Add(PickList.Section(L.Text("团队")));
            foreach (var preset in presets) column.Children.Add(Team(store, preset, who, Take));
            column.Children.Add(PickList.Divider());
        }
        column.Children.Add(new AgentList(store, new(store, one => who == new Who.Single(one)), one => Take(new Who.Single(one))));
        return column;
    });

    private static Button Team(AppStore store, Preset preset, Who? who, Action<Who> pick)
    {
        var to = new Who.Preset(preset.Id);
        return PickList.Row(preset.Name, preset.Line, who == to, enabled: true, new Avatars(store, store.People(to), 20, 3), () => pick(to));
    }

    private static StackPanel List(AppStore store, Who? who, bool teams, Action<Who?> pick, Action? gather, Nobody? none, Action close)
    {
        Action Then(Action act) => () =>
        {
            close();
            act();
        };
        var column = Parts.Column(0);
        void Add(UIElement part) => column.Children.Add(part);
        if (none is not null)
        {
            Add(PickList.Row(none.Title, none.Detail, who is null, enabled: true, null, Then(() => pick(null))));
            Add(PickList.Divider());
        }
        if (teams)
        {
            Add(PickList.Section(L.Text("团队")));
            foreach (var preset in store.Setup?.Presets ?? []) Add(Team(store, preset, who, to => Then(() => pick(to))()));
            if (gather is not null)
                Add(PickList.Row(L.Text("临时拉一支队伍"), L.Text("现在挑人，只用这一次，也能存成预设"), who is Who.Team, enabled: true, PeopleList.Lead(Icon.Plus), () =>
                {
                    gather();
                    close();
                }));
            Add(PickList.Row(L.Text("管理团队预设"), "", on: false, enabled: true, PeopleList.Lead(Icon.Settings), Then(store.OpenPresets)));
            Add(PickList.Divider());
        }
        Add(new PeopleList(store, new(store, one => who == new Who.Single(one)), one => Then(() => pick(new Who.Single(one)))(), close));
        return column;
    }
}

/// <summary>Who work goes to, as a form's field: their faces and name, and the list under it.</summary>
public sealed partial class WhoField : View
{
    private readonly AppStore store;
    private readonly string label;
    private readonly Nobody? none;
    private readonly DropDownButton button = new() { Padding = new(10, 5, 10, 6), MinHeight = 34, CornerRadius = Radius.Field };

    /// <param name="picked">The person picked another; null for <paramref name="none"/>.</param>
    public WhoField(AppStore store, string label, Who? who, Action<Who?> picked, bool teams = true, Nobody? none = null)
    {
        (this.store, this.label, this.none, Who) = (store, label, none, who);
        button.Click += (_, _) => WhoPicker.Open(store, button, Who, teams, to =>
        {
            Who = to;
            picked(to);
        }, none: none);
        Content = button;
        Watch(store, Draw, nameof(AppStore.Setup));
    }

    /// <summary>Who is picked now.</summary>
    public Who? Who
    {
        get;
        set
        {
            field = value;
            if (IsLoaded) Draw();
        }
    }

    private void Draw()
    {
        var name = Who is { } who ? store.Name(who) : none?.Title ?? L.Text("选一个");
        Say(button, label, Who is { } to ? new Avatars(store, store.People(to), 20, 4) : null, name);
    }

    /// <summary>What such a field's button shows, and says to assistive technology.</summary>
    internal static void Say(Button button, string label, UIElement? face, string name)
    {
        button.Content = Parts.Line(8, face, Parts.Text(name));
        Parts.Named(button, label);
        AutomationProperties.SetHelpText(button, name);
    }
}

/// <summary>The Agent a project's work goes to, as a form's field, and the Agents alone in the list under it.</summary>
public sealed partial class AgentField : View
{
    private readonly AppStore store;
    private readonly string label;
    private readonly DropDownButton button = new() { Padding = new(10, 5, 10, 6), MinHeight = 34, CornerRadius = Radius.Field };
    /// <summary>The list, while it is open.</summary>
    private AgentList? open;

    public AgentField(AppStore store, string label, One? agent, Action<One> picked)
    {
        (this.store, this.label, Agent) = (store, label, agent);
        button.Click += (_, _) => AgentList.Open(store, button, one => one == Agent, one =>
        {
            Agent = one;
            picked(one);
        }, opened: list => open = list, closed: () => open = null);
        Content = button;
        Watch(store, Draw, nameof(AppStore.Setup));
    }

    /// <summary>The Agent picked now.</summary>
    public One? Agent
    {
        get;
        set
        {
            if (field == value) return;
            field = value;
            if (IsLoaded) Draw();
            // It may have come by itself, with the list open.
            open?.Draw();
        }
    }

    private void Draw()
    {
        var person = Agent is { } one ? store.Person(one) : null;
        WhoField.Say(button, label, person is null ? null : new Avatar(store, person, 20), person?.Name ?? L.Text("选一个"));
    }
}

/// <summary>The Agents alone, to pick one from. The list follows what becomes of them while it is open: one just checked can be picked at once.</summary>
internal sealed partial class AgentList : View
{
    private readonly AppStore store;
    private readonly PeopleSearch search;
    private readonly Action<One> pick;
    private readonly KeyedPanel list = new();

    public AgentList(AppStore store, PeopleSearch search, Action<One> pick)
    {
        (this.store, this.search, this.pick) = (store, search, pick);
        Content = list;
        Watch(store, Draw, nameof(AppStore.Setup));
    }

    /// <summary>Open the list under <paramref name="under"/>. It closes once one is picked.</summary>
    /// <param name="on">Whether this one is the one picked now.</param>
    public static void Open(AppStore store, FrameworkElement under, Func<One, bool> on, Action<One> pick, Action<AgentList>? opened = null, Action? closed = null) =>
        Popover.Open(under, 340, close =>
        {
            var list = new AgentList(store, new(store, on), one =>
            {
                pick(one);
                close();
            });
            opened?.Invoke(list);
            return list;
        }, closed: closed);

    public void Draw()
    {
        var rows = search.Now.Agents;
        list.Show(rows.Count > 0 ? rows.Select(row => new Keyed(row.Who.Id, row, () => PeopleList.Row(store, row, pick)))
            : [new Keyed("nobody", null, () => new Border { Child = Parts.Text(PeopleSearch.NoAgent, color: Theme.Faint, wrap: true), Padding = new(9) })]);
    }
}
