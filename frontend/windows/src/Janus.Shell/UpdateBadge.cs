using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>A new Janus, in a line at the foot of the sidebar: how far it is and what to do, in the update page's own words. Nothing while there is none.</summary>
internal static class UpdateBadge
{
    public static Keyed? Of(AppStore store)
    {
        var (now, status) = (store.Services.Updater.Now, store.Services.Updater.Status);
        FrameworkElement? Shown() => now switch
        {
            Updater.Phase.Available => Helped(Opens(store, status.Title, Theme.Accent), L.Text("去「设置 › 关于」看更新内容、下载更新")),
            Updater.Phase.Downloading(var done) => Parts.Column(5, Parts.Row(6, 0, Opens(store, status.Title, Theme.Dim), Parts.Text($"{Math.Floor(done * 100)}%", Face.Fine, Theme.Dim)),
                Parts.Named(new ProgressBar { Maximum = 1, Value = done }, status.Title)),
            Updater.Phase.Verifying or Updater.Phase.Relaunching => Parts.Row(6, 1, new ProgressRing { Width = 12, Height = 12, MinWidth = 0, MinHeight = 0 }, Parts.Text(status.Title, Face.Fine, Theme.Dim)),
            Updater.Phase.Ready => Helped(Parts.Row(6, 0, Parts.Text(status.Title, Face.Fine, Theme.Dim), Act(store, status)), status.Note),
            Updater.Phase.Failed(true, var problem) => Helped(Parts.Column(2, Parts.Text(status.Title, Face.Fine, Theme.Del, wrap: true), Act(store, status)), problem.Title),
            _ => null,
        };
        if (Shown() is null) return null;
        // A part of a percent changes nothing that is seen.
        return new("update", (status.Title, status.Action, status.Progress is { } part ? Math.Floor(part * 100) : -1), () => new Border { Child = Shown(), Padding = new(8, 4, 8, 4) });
    }

    private static Button Opens(AppStore store, string words, Microsoft.UI.Xaml.Media.Brush ink) => Parts.Bare(Parts.Text(words, Face.Fine, ink), words, () => store.OpenSettings(SettingsSection.Updates));

    private static Button? Act(AppStore store, UpdateStatus status) =>
        status.Action is { } action ? Parts.Bare(Parts.Text(UpdateStatus.Label(action), Face.Fine, Theme.Accent), UpdateStatus.Label(action), () => _ = store.Update(action)) : null;

    private static T Helped<T>(T part, string help) where T : FrameworkElement
    {
        ToolTipService.SetToolTip(part, help);
        return part;
    }
}
