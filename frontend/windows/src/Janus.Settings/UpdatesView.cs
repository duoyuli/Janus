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

/// <summary>The top of the page, in one row: the app's icon, the version running, how the update stands and the way to what changed; at the end how it updates (`UpdateWay`), and the one thing to do. While a new
/// version downloads, that has the words' place. What the versions changed is long to read and has a sheet of its own (`WhatsNewView`).</summary>
internal sealed partial class UpdatesView : View
{
    private readonly AppStore root;
    private readonly KeyedPanel head = new(), does = new() { VerticalAlignment = VerticalAlignment.Center }, wrong = new();
    private readonly TextBlock way = Parts.Text("", Face.Note, Theme.Dim);
    /// <summary>What moves while a new version downloads.</summary>
    private (ProgressBar Bar, TextBlock Note, TextBlock Percent)? measure;
    /// <summary>The one thing to do, and 「更新内容」; null while there is none.</summary>
    private Button? act, notes;
    /// <summary>The keyboard was on the button and is with 「更新内容」 while there is none.</summary>
    private bool held;
    private readonly Button ways;

    private Updater Updater => root.Services.Updater;

    public UpdatesView(AppStore root)
    {
        this.root = root;
        var line = Parts.Line(5, way, Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        line.Padding = new(8, 4, 8, 5);
        // It stays while all around it changes: what opens from it would go with it.
        ways = Popover.Under(Parts.Bare(line, "", () => { }), 360, _ => new UpdateWay(Updater));
        ways.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(ways, L.Text("改更新方式"));
        Content = Parts.Column(14, new Ends(head, Parts.Line(0, ways, does)) { Least = 240 }, wrong);
        Watch(Updater, Draw);
    }

    private void Draw()
    {
        var (status, pressed) = (Updater.Status, Focused(act));
        way.Text = $"{(Updater.Automatic ? L.Text("自动更新") : L.Text("手动更新"))} · {UpdateWay.Title(Updater.Following)}";
        Parts.Named(ways, way.Text);
        // A download moves many times a second. Its measure alone is written anew: a button made again under the pointer would lose the click.
        var lasting = status.Progress is null ? status : status with { Progress = 0, Note = "" };
        head.Show([new("head", (lasting, Updater.VersionNotes.Count), () => Head(status))]);
        if (status.Action is null) act = null;
        does.Show(status.Action is { } action ? [new("act", action, () => act = Act(action))] : []);
        // By itself it ends where the page does, and the ground it is lit on goes past that.
        ways.Margin = new(0, 0, status.Action is null ? -8 : 8, 0);
        wrong.Show(status.Problem is { } problem ? [new("problem", problem, () => ProblemView.Note(problem, root))] : []);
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
        if ((status.Progress, measure) is not ({ } done, var (bar, note, percent))) return;
        bar.Value = done;
        note.Text = status.Note;
        percent.Text = $"{Math.Floor(done * 100)}%";
    }

    private static bool Focused(Button? button) => button is not null && button.FocusState != FocusState.Unfocused;

    /// <summary>The app's icon, and beside it the version with how the update stands under it, or the download.</summary>
    private Grid Head(UpdateStatus status)
    {
        (measure, notes) = (null, null);
        if (Updater.VersionNotes is { Count: > 0 } changed)
        {
            var words = Parts.Text(L.Text("更新内容"), Face.Note, Theme.Faint);
            words.TextDecorations = Windows.UI.Text.TextDecorations.Underline;
            notes = Parts.Bare(words, L.Text("更新内容"), () => root.Show(new WhatsNewSheet(Updater.VersionNotes)));
        }
        var title = Parts.Text(status.Title, status.Progress is not null ? Face.Strong : status.News ? Face.NoteStrong : Face.Note, status.News ? Theme.Ink : Theme.Faint, wrap: true);
        AutomationProperties.SetLiveSetting(title, AutomationLiveSetting.Polite);
        var said = status.Progress is null ? Stands(status, title) : Downloads(status, title);
        said.VerticalAlignment = VerticalAlignment.Center;
        // The icon has a clear margin all round, a tenth of its canvas: out by it, what is seen of it starts on the page's line.
        var icon = new Image { Source = new BitmapImage(new(Path.Combine(AppContext.BaseDirectory, "icon.png"))) { DecodePixelWidth = 92 }, Width = 46, Height = 46, Margin = new(-4.6, 0, 0, 0) };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        return Parts.Row(12, 1, icon, said);
    }

    private StackPanel Stands(UpdateStatus status, TextBlock title)
    {
        var version = Parts.Text(Updater.Current == "0" ? L.Text("开发版") : Updater.Current);
        version.IsTextSelectionEnabled = true;
        var line = new Flow { Across = 7, Down = 2 };
        if (status.Busy) line.Children.Add(new ProgressRing { Width = 12, Height = 12, MinWidth = 0, MinHeight = 0 });
        line.Children.Add(title);
        if (notes is not null)
        {
            line.Between.Add(Dot());
            foreach (var part in new UIElement[] { line.Between.First(), notes }) line.Children.Add(part);
        }
        return Parts.Column(1, Parts.Line(6, Parts.Text("Janus", Face.Strong), version, Versions.IsCandidate(Updater.Current) ? Parts.Tag(L.Text("测试版")) : null), line,
            status.Note.Length == 0 ? null : Parts.Text(status.Note, Face.Note, Theme.Faint, wrap: true));
    }

    private StackPanel Downloads(UpdateStatus status, TextBlock title)
    {
        var bar = Parts.Named(new ProgressBar { Maximum = 1, Margin = new(0, 6, 0, 4) }, status.Title);
        var (note, percent) = (Parts.Text("", Face.Note, Theme.Faint), Parts.Text("", Face.Note, Theme.Faint));
        measure = (bar, note, percent);
        return Parts.Column(0, title, bar, Parts.Row(12, 0, Parts.Line(7, note, notes is null ? null : Dot(), notes), percent));
    }

    private static TextBlock Dot() => Parts.Text("·", Face.Note, Theme.Faint);

    private Button Act(UpdateAction action)
    {
        void Do() => _ = root.Update(action);
        var button = action == UpdateAction.Check ? Parts.Plain(UpdateStatus.Label(action), Do) : Parts.Primary(UpdateStatus.Label(action), Do);
        button.VerticalAlignment = VerticalAlignment.Center;
        return KeyedPanel.Renamed(button, "act");
    }
}

/// <summary>How the app updates, to change: whether updates install themselves, and which releases to follow.</summary>
internal sealed partial class UpdateWay : View
{
    private readonly KeyedPanel rows = new() { Margin = new(10, 0, 10, 0) };
    private readonly Updater updater;

    public UpdateWay(Updater updater)
    {
        this.updater = updater;
        Content = rows;
        Watch(updater, Draw);
    }

    public static string Title(Channel channel) => channel == Channel.Rc ? L.Text("测试版") : L.Text("稳定版");

    private void Draw() => rows.Show([
        new("automatic", updater.Automatic, () => Parts.Setting(L.Text("自动更新"), L.Text("有新版本就下载好，没有事在做时装上"),
            new Switch(L.Text("自动更新"), updater.Automatic, turned => updater.Automatic = turned) { Takes = updater.Enabled })),
        new("channel", (updater.Following, updater.Status.Busy), () => Parts.Setting(L.Text("更新渠道"), "",
            new Segmented<Channel>(L.Text("更新渠道"), [(Channel.Stable, Title(Channel.Stable)), (Channel.Rc, Title(Channel.Rc))], updater.Following, picked => updater.Following = picked)
            { IsEnabled = updater.Enabled && updater.Now is not Updater.Phase.Relaunching }, last: true)),
        // Too long for the words beside the two channels.
        .. updater.ChannelNote is { Length: > 0 } note ? [new Keyed("note", note, () => Note(note))] : Array.Empty<Keyed>(),
    ]);

    private static TextBlock Note(string words)
    {
        var note = Parts.Text(words, Face.Note, Theme.Faint, wrap: true);
        note.Margin = new(0, 0, 0, 10);
        return note;
    }
}
