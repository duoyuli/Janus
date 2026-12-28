using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Janus.Settings;

/// <summary>The version running and what comes after it: how the update stands with the one thing to do, whether updates install themselves and which releases to follow. What
/// the versions changed is long to read and has a sheet of its own (`WhatsNewView`).</summary>
internal sealed partial class UpdatesView : View
{
    private readonly AppStore root;
    private readonly KeyedPanel rows = new();
    /// <summary>What moves while a new version downloads.</summary>
    private (ProgressBar Bar, TextBlock Note, TextBlock Percent)? measure;

    private Updater Updater => root.Services.Updater;

    public UpdatesView(AppStore root)
    {
        this.root = root;
        Content = rows;
        Watch(Updater, Draw);
    }

    private void Draw()
    {
        var (status, on) = (Updater.Status, Updater.Enabled);
        // A download moves many times a second. Its measure alone is written anew: a button made again under the pointer would lose the click.
        var lasting = status.Progress is null ? status : status with { Progress = 0, Note = "" };
        rows.Show([
            new("head", (lasting, Updater.VersionNotes.Count), () => Head(status)),
            new("automatic", Updater.Automatic, () => Parts.Setting(L.Text("自动更新"), L.Text("有新版本就下载好，没有事在做时装上"),
                new Switch(L.Text("自动更新"), Updater.Automatic, turned => Updater.Automatic = turned) { Takes = on })),
            new("channel", (Updater.Following, Updater.ChannelNote, status.Busy), () => Parts.Setting(L.Text("更新渠道"), Updater.ChannelNote,
                new Segmented<Channel>(L.Text("更新渠道"), [(Channel.Stable, L.Text("稳定版")), (Channel.Rc, L.Text("测试版"))], Updater.Following, picked => Updater.Following = picked)
                { IsEnabled = on && Updater.Now is not Updater.Phase.Relaunching })),
        ]);
        if ((status.Progress, measure) is not ({ } done, var (bar, note, percent))) return;
        bar.Value = done;
        note.Text = status.Note;
        percent.Text = $"{Math.Floor(done * 100)}%";
    }

    /// <summary>The app's icon, name and version, how the update stands under them, and the one thing to do, with what changed beside it.</summary>
    private StackPanel Head(UpdateStatus status)
    {
        var version = Parts.Text(Updater.Current == "0" ? L.Text("开发版") : Updater.Current, Face.MonoText, Theme.Dim);
        version.IsTextSelectionEnabled = true;
        var title = Parts.Text(status.Title, wrap: true);
        AutomationProperties.SetLiveSetting(title, AutomationLiveSetting.Polite);
        var name = Parts.Line(8, Parts.Heading(Parts.Text("Janus", Face.PaneTitle)), version, Versions.IsCandidate(Updater.Current) ? Parts.Tag(L.Text("测试版")) : null);
        name.Margin = new(0, 0, 0, 5);
        var words = Parts.Column(1, name, status.Busy ? Parts.Row(7, 1, new ProgressRing { Width = 12, Height = 12, MinWidth = 0, MinHeight = 0 }, title) : title);
        measure = null;
        if (status.Progress is not null)
        {
            var bar = Parts.Named(new ProgressBar { Maximum = 1 }, status.Title);
            bar.Margin = new(0, 8, 0, 6);
            words.Children.Add(bar);
            var (note, percent) = (Parts.Text("", Face.Note, Theme.Faint), Parts.Text("", Face.Note, Theme.Faint));
            words.Children.Add(Parts.Row(12, 0, note, percent));
            measure = (bar, note, percent);
        }
        else if (status.Note.Length > 0) words.Children.Add(Parts.Text(status.Note, Face.Note, Theme.Faint, wrap: true));
        words.VerticalAlignment = VerticalAlignment.Center;
        // The icon has a clear margin all round, a tenth of its canvas: out by it, what is seen of it starts on the page's line.
        var icon = new Image { Source = new BitmapImage(new(Path.Combine(AppContext.BaseDirectory, "icon.png"))) { DecodePixelWidth = 144 }, Width = 72, Height = 72, Margin = new(-7.2, 0, 0, 0) };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        var notes = Updater.VersionNotes;
        var row = Parts.Row(14, 1, icon, words, notes.Count == 0 ? null : Parts.Plain(L.Text("更新内容"), () => root.Show(new WhatsNewSheet(notes))), status.Action is { } action ? Act(action) : null);
        row.MinHeight = 72;
        var head = Parts.Column(14, row, status.Problem is { } problem ? ProblemView.Note(problem, root) : null);
        head.Margin = new(0, 0, 0, 20);
        return head;
    }

    private Button Act(UpdateAction action)
    {
        void Do() => _ = root.Update(action);
        return action == UpdateAction.Check ? Parts.Plain(UpdateStatus.Label(action), Do) : Parts.Primary(UpdateStatus.Label(action), Do);
    }
}
