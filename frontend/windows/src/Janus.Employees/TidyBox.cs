using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Employees;

/// <summary>The list tidied up: what 招聘顾问 suggests to merge and to archive, each to accept or let go. Nothing happens to anyone without a click here.</summary>
internal sealed partial class TidyBox : UserControl
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly Json tidy;
    private readonly StackPanel rows = Parts.Column(0);
    private readonly Button turn;

    public TidyBox(AppStore root, EmployeesStore store, Json tidy)
    {
        (this.root, this.store, this.tidy) = (root, store, tidy);
        IsTabStop = false;
        turn = Parts.Plain("", () =>
        {
            store.TidyOpen = !store.TidyOpen;
            Lay();
        });
        var words = Parts.Column(1, Parts.Text(tidy["title"].Str, Face.Strong, wrap: true), Parts.Text(tidy["line"].Str, Face.Note, Theme.Dim, wrap: true));
        Content = new Border { Child = Parts.Column(0, Parts.Row(12, 0, words, turn), rows), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14), Margin = new(0, 0, 0, 26) };
        Lay();
    }

    private void Lay()
    {
        var words = store.TidyOpen ? L.Text("收起") : L.Text("看建议");
        Parts.Named(turn, words).Content = words;
        rows.Children.Clear();
        if (!store.TidyOpen) return;
        foreach (var s in tidy["suggestions"].Array) rows.Children.Add(Row(s));
    }

    private Border Row(Json s)
    {
        Many<Person> people = [.. s["merge"]["from"].Array.Append(s["merge"]["into"]).Append(s["archive"]["who"]).Where(p => !p.IsNull).Select(Person.Of)];
        var words = Parts.Column(1, Parts.Text(s["title"].Str, wrap: true), Parts.Text(s["why"].Str, Face.Note, Theme.Dim, wrap: true));
        return new()
        {
            Child = Parts.Row(12, 1, new Avatars(root, people, 24, 4), words, Parts.Plain(L.Text("不用"), () => _ = store.SettleTidy(s["n"].Int ?? 0, accept: false)), Parts.Primary(s["action"].Str, () => _ = store.AcceptTidy(s))),
            Padding = new(0, 12, 0, 0),
        };
    }
}
