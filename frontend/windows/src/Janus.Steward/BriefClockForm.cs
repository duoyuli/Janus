using System.Globalization;
using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The time the daily brief is written and where else it goes, as the person changes them until 「保存」.</summary>
internal sealed partial class BriefClockForm : View
{
    private readonly TextBlock zone = Parts.Text("", Face.Note, Theme.Faint, wrap: true);
    private readonly StewardStore store;

    public BriefClockForm(StewardStore store, Action close)
    {
        this.store = store;
        var brief = store.View!.Setup.Brief;
        var at = TimeOnly.TryParseExact(brief.At, "HH:mm", CultureInfo.InvariantCulture, DateTimeStyles.None, out var now) ? now : new(8, 30);
        var (hour, minute, to) = (at.Hour, at.Minute, brief.To.ToDictionary(t => t.Field, t => t.On));
        Button save = null!;
        save = Parts.Primary(L.Text("保存"), () => _ = StewardParts.Once(save, async () =>
        {
            if (await store.BriefAt(hour, minute, to)) close();
        }));
        var ends = Parts.Line(8, Parts.Plain(L.Text("取消"), close), save);
        ends.HorizontalAlignment = HorizontalAlignment.Right;
        var column = Parts.Column(14, Parts.Row(12, 0, Parts.Text(L.Text("每天几点写"), Face.Strong), TimeFields.Of(hour, minute, (h, m) => (hour, minute) = (h, m))), zone);
        foreach (var t in brief.To)
            column.Children.Add(Parts.Row(12, 0, Lines.Two(L.Text($"也发到{t.Label}"), t.Note), new Switch(L.Text($"也发到{t.Label}"), t.On, on => to[t.Field] = on) { Takes = t.Takes }));
        column.Children.Add(ends);
        column.Padding = new(12);
        Content = column;
        Watch(store, Draw, nameof(StewardStore.Zone));
        _ = store.LoadZone();
    }

    private void Draw()
    {
        zone.Text = L.Text($"按 Janus 的时区（{store.Zone}）");
        zone.Visibility = store.Zone.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
    }
}
