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

/// <summary>The app at the top: its name, the version running and how the update stands, with the one thing to do. Then whether updates install themselves and which releases to follow. What
/// the versions changed is long to read and has a sheet of its own (`WhatsNewView`).</summary>
internal sealed partial class UpdatesView : View
{
    private readonly AppStore root;
    private readonly KeyedPanel head = new(), rows = new();
    /// <summary>What moves while a new version downloads.</summary>
    private (ProgressBar Bar, TextBlock Note, TextBlock Percent)? measure;
    /// <summary>The one thing to do, and 「更新内容」; null while there is none.</summary>
    private Button? act, notes;
    /// <summary>The keyboard was on the button and is with 「更新内容」 while there is none.</summary>
    private bool held;

    private Updater Updater => root.Services.Updater;

    public UpdatesView(AppStore root)
    {
        this.root = root;
        Content = Parts.Column(0, head, Parts.Block(L.Text("更新"), rows));
        Watch(Updater, Draw);
    }

    private void Draw()
    {
        var (status, on, pressed) = (Updater.Status, Updater.Enabled, Focused(act));
        // A download moves many times a second. Its measure alone is written anew: a button made again under the pointer would lose the click.
        var lasting = status.Progress is null ? status : status with { Progress = 0, Note = "" };
        head.Show([new("head", (lasting, Updater.VersionNotes.Count), () => Head(status))]);
        if (pressed && act is null)
        {
            held = true;
            notes?.Focus(FocusState.Programmatic);
        }
        else if (held && act is not null)
        {
            if (Focused(notes)) act.Focus(FocusState.Programmatic);
            held = false;
        }
        rows.Show([
            new("automatic", Updater.Automatic, () => Parts.Setting(L.Text("自动更新"), L.Text("有新版本就下载好，没有事在做时装上"),
                new Switch(L.Text("自动更新"), Updater.Automatic, turned => Updater.Automatic = turned) { Takes = on })),
            new("channel", (Updater.Following, Updater.ChannelNote, status.Busy), () => Parts.Setting(L.Text("更新渠道"), Updater.ChannelNote,
                new Segmented<Channel>(L.Text("更新渠道"), [(Channel.Stable, L.Text("稳定版")), (Channel.Rc, L.Text("测试版"))], Updater.Following, picked => Updater.Following = picked)
                { IsEnabled = on && Updater.Now is not Updater.Phase.Relaunching }, last: true)),
        ]);
        if ((status.Progress, measure) is not ({ } done, var (bar, note, percent))) return;
        bar.Value = done;
        note.Text = status.Note;
        percent.Text = $"{Math.Floor(done * 100)}%";
    }

    private static bool Focused(Button? button) => button is not null && button.FocusState != FocusState.Unfocused;

    /// <summary>The app's icon and name; under them, in one line, the version running, how the update stands and the way to what changed; at the end the one thing to do.</summary>
    private StackPanel Head(UpdateStatus status)
    {
        (measure, act, notes) = (null, null, null);
        var version = Parts.Text(Updater.Current == "0" ? L.Text("开发版") : Updater.Current, color: Theme.Dim);
        version.IsTextSelectionEnabled = true;
        var title = Parts.Text(status.Title, status.News ? Face.Strong : null, status.News ? Theme.Ink : Theme.Dim, wrap: true);
        AutomationProperties.SetLiveSetting(title, AutomationLiveSetting.Polite);
        var line = new Flow { Across = 7, Down = 2 };
        if (status.Busy) line.Children.Add(new ProgressRing { Width = 12, Height = 12, MinWidth = 0, MinHeight = 0 });
        line.Children.Add(Then(version));
        if (Updater.VersionNotes is { Count: > 0 } changed)
        {
            var words = Parts.Text(L.Text("更新内容"), color: Theme.Dim);
            words.TextDecorations = Windows.UI.Text.TextDecorations.Underline;
            notes = Parts.Bare(words, L.Text("更新内容"), () => root.Show(new WhatsNewSheet(Updater.VersionNotes)));
            line.Children.Add(Then(title));
            line.Children.Add(notes);
        }
        else line.Children.Add(title);
        var said = Parts.Column(4, Parts.Line(10, Parts.Heading(Parts.Text("Janus", Face.Display)), Versions.IsCandidate(Updater.Current) ? Parts.Tag(L.Text("测试版")) : null), line);
        if (status.Progress is not null)
        {
            var bar = Parts.Named(new ProgressBar { Maximum = 1 }, status.Title);
            bar.Margin = new(0, 6, 0, 2);
            said.Children.Add(bar);
            var (note, percent) = (Parts.Text("", Face.Note, Theme.Faint), Parts.Text("", Face.Note, Theme.Faint));
            said.Children.Add(Parts.Row(12, 0, note, percent));
            measure = (bar, note, percent);
        }
        else if (status.Note.Length > 0) said.Children.Add(Parts.Text(status.Note, Face.Note, Theme.Faint, wrap: true));
        said.VerticalAlignment = VerticalAlignment.Center;
        // The icon has a clear margin all round, a tenth of its canvas: out by it, what is seen of it starts on the page's line.
        var icon = new Image { Source = new BitmapImage(new(Path.Combine(AppContext.BaseDirectory, "icon.png"))) { DecodePixelWidth = 152 }, Width = 76, Height = 76, Margin = new(-7.6, 0, 0, 0) };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        if (status.Action is { } action) act = Act(action);
        var row = Parts.Row(18, 1, icon, said, act);
        row.MinHeight = 76;
        return Parts.Column(14, row, status.Problem is { } problem ? ProblemView.Note(problem, root) : null);

        // The dot stays with what it is after, where the line goes on in the next one.
        static Grid Then(TextBlock words) => Parts.Row(7, 0, words, Parts.Text("·", color: Theme.Faint));
    }

    private Button Act(UpdateAction action)
    {
        void Do() => _ = root.Update(action);
        var button = action == UpdateAction.Check ? Parts.Plain(UpdateStatus.Label(action), Do) : Parts.Primary(UpdateStatus.Label(action), Do);
        button.VerticalAlignment = VerticalAlignment.Center;
        return KeyedPanel.Renamed(button, "act");
    }
}
