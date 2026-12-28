using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Steward;

/// <summary>In the steward's settings, the wiki and the person's Git repository: not connected, what it is for and a way to connect (an address, tested line by line before it is kept);
/// connected, how the sync goes, with a way to sync now and to disconnect. Every word and choice is the server's.</summary>
internal sealed partial class WikiSync : View
{
    private readonly StewardStore store;
    private readonly WikiStore wiki;
    private readonly KeyedPanel parts = new() { Spacing = 12 };
    private readonly Border row;
    private WikiAddressForm? form;

    public WikiSync(StewardStore store)
    {
        (this.store, wiki) = (store, store.Wiki);
        Content = row = Parts.Lined(parts);
        Watch(store, Draw, nameof(StewardStore.Read));
        Watch(wiki, Draw, nameof(WikiStore.Address));
    }

    private void Draw()
    {
        var remote = store.View?.Wiki.Remote;
        row.Visibility = remote is null ? Visibility.Collapsed : Visibility.Visible;
        if (remote is null) return;
        var address = remote.Connected ? null : wiki.Address;
        var left = form is not null && address is null && form.Descendant<Microsoft.UI.Xaml.Controls.Control>(c => c.FocusState != FocusState.Unfocused) is not null;
        if (form?.Address != address) form = address is null ? null : new(wiki, address, remote);
        parts.Show([
            new("head", (remote.Connected, remote.Line, remote.Ask is null, address is null), () => Head(remote, address is null)),
            .. remote.Connected && remote.Detail.Length > 0 && remote.Problem is null ? [new Keyed("detail", remote.Detail, () => Parts.Text(remote.Detail, Face.Note, Theme.Faint, wrap: true))] : Array.Empty<Keyed>(),
            .. remote.Connected ? Notes(remote, wiki) : [],
            .. form is { } filling ? [new Keyed("form", filling, () => filling)] : Array.Empty<Keyed>(),
        ]);
        // The keyboard goes on from where the form was.
        if (left) parts.UpdateLayout();
        if (left) parts.Descendant<Button>(b => b.IsEnabled)?.Focus(FocusState.Programmatic);
    }

    private Grid Head(WikiRemote remote, bool idle)
    {
        UIElement? acts = null;
        if (remote.Connected)
        {
            Button now = null!;
            now = Parts.Plain(remote.Sync, () => _ = StewardParts.Once(now, wiki.Sync));
            now.IsEnabled = remote.Ask is null;
            acts = Parts.Line(8, now, Parts.Named(Parts.Plain(remote.Disconnect, () => _ = wiki.Disconnect(remote)), L.Text("不再同步 Wiki")));
        }
        else if (idle) acts = Parts.Plain(remote.Connect, () => wiki.Address = new());
        var words = Lines.Two(L.Text("同步到 Git 仓库"), remote.Line);
        words.VerticalAlignment = VerticalAlignment.Center;
        return Parts.Row(20, 0, words, acts);
    }

    /// <summary>What about the sync needs the person: that it failed, what only they can decide, and the pages both sides of which were kept for them. None while it goes well.</summary>
    public static IEnumerable<Keyed> Notes(WikiRemote remote, WikiStore wiki)
    {
        if (remote.Problem is { } problem) yield return new("sync problem", problem, () => ProblemView.Note(problem, wiki.Root, wiki.Sync));
        if (remote.Ask is { } ask)
            yield return new("sync ask", ask, () =>
            {
                var answers = new Flow();
                foreach (var a in ask.Choices)
                {
                    Button button = null!;
                    button = Parts.Plain(a.Label, () => _ = StewardParts.Once(button, () => wiki.Answer(a.Choice)));
                    answers.Children.Add(button);
                }
                return Ground(Parts.Column(8, StewardParts.Readable(ask.Line, Face.Note), answers));
            });
        foreach (var page in remote.Tidy) yield return new("sync tidy " + page, page, () => Ground(StewardParts.Readable(page, Face.Note)));
    }

    private static Border Ground(UIElement content) => new() { Child = content, Background = Theme.Alarm, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Control, Padding = new(10, 8, 10, 8) };
}

/// <summary>The address of the repository, and how its test went, a line for each step.</summary>
internal sealed partial class WikiAddressForm : View
{
    private readonly TextField url;

    public WikiAddressForm(WikiStore wiki, WikiAddress address, WikiRemote remote)
    {
        Address = address;
        void Go() => _ = wiki.Connect();
        url = new(remote.Connect, address.Url, t => address.Url = t, remote.Hint, mono: true, enter: Go);
        var busy = new ProgressRing { Width = 14, Height = 14, MinWidth = 0, MinHeight = 0, VerticalAlignment = VerticalAlignment.Center };
        Parts.Named(busy, L.Text("正在测试…"));
        var (test, cancel, checks) = (Parts.Primary(remote.Test, Go), Parts.Plain(L.Text("取消"), () => wiki.Address = null), new KeyedPanel { Spacing = 8 });
        // How the test went is read out as it comes.
        AutomationProperties.SetLiveSetting(checks, AutomationLiveSetting.Polite);
        Content = Parts.Column(10, Parts.Text(remote.Note, Face.Note, Theme.Dim, wrap: true), Parts.Row(8, 0, url, busy, test, cancel), checks);
        Watch(address, () =>
        {
            (busy.IsActive, busy.Visibility) = (address.Testing, address.Testing ? Visibility.Visible : Visibility.Collapsed);
            (test.IsEnabled, cancel.IsEnabled) = (address.Ready, !address.Testing);
            checks.Visibility = address.Checks.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
            checks.Show(address.Checks.Select((c, i) => new Keyed($"{i}", c, () => Check(c))));
        });
        Loaded += (_, _) => { if (address.Url.Length == 0) url.TakeFocus(); };
    }

    public WikiAddress Address { get; }

    private static Grid Check(WikiCheck c)
    {
        var dot = new Ellipse { Width = 7, Height = 7, Fill = c.Tone.Brush(), VerticalAlignment = VerticalAlignment.Top, Margin = new(0, 7, 0, 0) };
        return Parts.Row(8, 1, dot, Parts.Column(1, StewardParts.Readable(c.Line), c.Detail.Length == 0 ? null : StewardParts.Readable(c.Detail, Face.Note, Theme.Faint)));
    }
}
