using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.People;

/// <summary>Everyone who may be picked, to search by name or by what they do. When nobody suits, 招聘顾问 designs who is missing.</summary>
public sealed partial class PeopleList : View
{
    private readonly AppStore store;
    private readonly PeopleSearch search;
    private readonly Action<One> pick;
    private readonly Action close;
    private readonly Action<string>? turn;
    private readonly KeyedPanel list = new();

    /// <param name="close">Close what it is in: the person goes to talk with 招聘顾问.</param>
    /// <param name="follows">What says who is picked, where that changes while the list is open.</param>
    /// <param name="turn">Takes a whole group in or out, where groups are taken as one.</param>
    public PeopleList(AppStore store, PeopleSearch search, Action<One> pick, Action close, Observable? follows = null, Action<string>? turn = null)
    {
        (this.store, this.search, this.pick, this.close, this.turn) = (store, search, pick, close, turn);
        var column = Parts.Column(0);
        if (search.Searchable)
        {
            var find = Parts.Named(new TextBox { PlaceholderText = L.Text("找人：名字或职责"), FontSize = Face.Text.Size, FontFamily = Face.Sans, Margin = new(3, 3, 3, 2), IsSpellCheckEnabled = false }, L.Text("找人"));
            find.TextChanged += (_, _) => search.Query = find.Text;
            find.Loaded += (_, _) => find.Focus(FocusState.Programmatic);
            // Down is for who was looked for, so it passes what is offered above them; Tab and Up get there.
            // While an input method composes the arrows are for its candidates.
            var composing = false;
            find.TextCompositionStarted += (_, _) => composing = true;
            find.TextCompositionEnded += (_, _) => composing = false;
            find.PreviewKeyDown += (_, e) => e.Handled = !composing && e.Key == VirtualKey.Down && ToFirst();
            column.Children.Add(find);
        }
        column.Children.Add(list);
        Content = column;
        Watch(search, Draw);
        Watch(store, Draw, nameof(AppStore.Setup));
        if (follows is not null) Watch(follows, Draw);
    }

    private void Draw()
    {
        var now = search.Now;
        list.Show(Rows(now));
        // The button stays the one it is, and keeps the keyboard, while what it does turns around.
        foreach (var part in now.Parts)
            if (part.Group is not null && list.Of(Key(part)) is Grid { Children: [_, Button all] })
            {
                Parts.Named(all, part.Whole ? L.Text($"取消全选 {part.Title}") : L.Text($"全选 {part.Title}"));
                all.Content = Parts.Text(part.Whole ? L.Text("取消全选") : L.Text("全选"), Face.Note, Theme.Dim);
            }
    }

    /// <summary>The focus goes to the first who may be picked; false when there is nobody.</summary>
    private bool ToFirst() =>
        search.Now.Everyone.FirstOrDefault(r => r.Enabled) is { } first && list.Of(Key(first)) is Button row && row.Focus(FocusState.Keyboard);

    private static string Key(PeopleSearch.Row row) => $"{row.Who.What} {row.Who.Id}";
    private static string Key(PeopleSearch.Part part) => $"part {part.Title}";

    private IEnumerable<Keyed> Rows(PeopleSearch.Found now)
    {
        if (store.OffersRecruiter)
            yield return new("recruiter", null, () => PickList.Row(L.Text("没有合适的人？找招聘顾问"), L.Text("说说你要做的事，它设计好数字员工，你确认后创建"), on: false, enabled: true, Lead(Icon.Person), () =>
            {
                close();
                _ = store.ChatWithRecruiter();
            }));
        if (now.Agents.Count > 0) yield return new("agents", null, () => PickList.Section("Agent"));
        foreach (var row in now.Agents) yield return Row(row);
        foreach (var part in now.Parts)
        {
            yield return new(Key(part), part.Group, () => Heading(part));
            foreach (var row in part.People) yield return Row(row);
        }
        if (now.Rest > 0) yield return new("rest", now.Rest, () => PickList.Row(L.Text($"其余 {now.Rest} 位"), "", on: false, enabled: true, null, () => search.All = true));
        if (now.Nobody is { } nobody)
            yield return new("nobody", nobody, () => new Border { Child = Parts.Text(nobody, color: Theme.Faint, wrap: true), Padding = new(9) });
    }

    /// <summary>What a part is called, and beside it the button that takes all of it, which <see cref="Draw"/> gives its words.</summary>
    private FrameworkElement Heading(PeopleSearch.Part part)
    {
        var title = PickList.Section(part.Title);
        if (part.Group is not { } group || turn is null) return title;
        var all = Parts.Link("", () => turn(group));
        (all.Margin, all.VerticalAlignment) = (new(0, 6, 5, 0), VerticalAlignment.Center);
        return Parts.Row(8, 0, title, all);
    }

    private Keyed Row(PeopleSearch.Row row) => new(Key(row), row, () => Row(store, row, pick));

    /// <summary>One to pick: their face, their name and what they do.</summary>
    internal static Button Row(AppStore store, PeopleSearch.Row row, Action<One> pick) =>
        PickList.Row(row.Person.Name, row.Detail, row.On, row.Enabled, new Avatar(store, row.Person, 24), () => pick(row.Who));

    /// <summary>A symbol where the others have a face.</summary>
    internal static Grid Lead(Icon icon) => new() { Width = 24, Children = { Parts.Symbol(icon) } };
}
