using System.Globalization;
using Janus.Base;
using Janus.Design;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>A time of day as a form's fields (a Loop's, the daily brief's): the hour and the minute picked apart, in Janus's time zone, and never a date, so nothing converts it through this computer's
/// own zone.</summary>
public static class TimeFields
{
    public static StackPanel Of(int hour, int minute, Action<int, int> picked)
    {
        ComboBox Part(string label, IReadOnlyList<int> all, int now, Action<int> pick)
        {
            var part = Parts.Named(new ComboBox { ItemsSource = all.Select(n => n.ToString("00", CultureInfo.InvariantCulture)).ToList(), SelectedIndex = all.ToList().IndexOf(now) }, label);
            part.SelectionChanged += (_, _) => { if (part.SelectedIndex >= 0) pick(all[part.SelectedIndex]); };
            return part;
        }
        void Say() => picked(hour, minute);
        return Parts.Line(6, Part(L.Text("时"), [.. Enumerable.Range(0, 24)], hour, h => { hour = h; Say(); }), Parts.Text(":", color: Theme.Dim),
            Part(L.Text("分"), Clock.Minutes(minute), minute, m => { minute = m; Say(); }));
    }
}
