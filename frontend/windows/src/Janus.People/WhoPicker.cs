using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>A first choice of its own in a list of people, such as 「只告诉我」: nobody.</summary>
public sealed record Nobody(string Title, string Detail);

/// <summary>Who a piece of work goes to, picked in a popover: a preset, a team put together on the spot where that is offered, or one person.</summary>
public static class WhoPicker
{
    /// <summary>Open the list under <paramref name="under"/>. It closes once someone is picked.</summary>
    /// <param name="teams">Teams are offered: not where only one person will do (a loose chat, who watches).</param>
    /// <param name="pick">Given null for <paramref name="none"/>.</param>
    /// <param name="gather">Starts a team put together for this once; null where that is not offered.</param>
    public static void Open(AppStore store, FrameworkElement under, Who? who, bool teams, Action<Who?> pick, Action? gather = null, Nobody? none = null)
    {
        // The team's own list opens once this one is gone: closing gives the focus back to what it was opened from, and would take it from the other.
        var gathers = false;
        Popover.Open(under, 340, close => List(store, who, teams, pick, gather is null ? null : () => gathers = true, none, close), closed: () => { if (gathers) gather?.Invoke(); });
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
            foreach (var preset in store.Setup?.Presets ?? [])
            {
                var to = new Who.Preset(preset.Id);
                Add(PickList.Row(preset.Name, preset.Line, who == to, enabled: true, new Avatars(store, store.People(to), 20, 3), Then(() => pick(to))));
            }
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
    private One? agent;

    public AgentField(AppStore store, string label, One? agent, Action<One> picked)
    {
        (this.store, this.label, this.agent) = (store, label, agent);
        button.Click += (_, _) => Popover.Open(button, 340, close => List(one =>
        {
            this.agent = one;
            Draw();
            picked(one);
            close();
        }));
        Content = button;
        Watch(store, Draw, nameof(AppStore.Setup));
    }

    private StackPanel List(Action<One> pick)
    {
        var column = Parts.Column(0);
        foreach (var row in new PeopleSearch(store, one => one == agent).Now.Agents) column.Children.Add(PeopleList.Row(store, row, pick));
        if (column.Children.Count == 0) column.Children.Add(new Border { Child = Parts.Text(PeopleSearch.NoAgent, color: Theme.Faint, wrap: true), Padding = new(9) });
        return column;
    }

    private void Draw()
    {
        var person = agent is { } one ? store.Person(one) : null;
        WhoField.Say(button, label, person is null ? null : new Avatar(store, person, 20), person?.Name ?? L.Text("选一个"));
    }
}
