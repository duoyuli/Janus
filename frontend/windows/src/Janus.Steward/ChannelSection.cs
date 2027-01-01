using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Steward;

/// <summary>Settings › 管家 › 聊天渠道: the chat apps the person can talk to the steward in, each connected on its own.</summary>
internal sealed partial class ChannelsSection : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel channels = new();

    public ChannelsSection(StewardStore store)
    {
        this.store = store;
        Content = channels;
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View is { } view) channels.Show(view.Channels.Rows.Select(c => new Keyed(c.Id, null, () => new ChannelSection(store, c.Id))));
    }
}

/// <summary>One chat app: connect a bot of the person's to the steward: what to know before, the code to scan, the number the phone may ask for, then how the connection stands. Every word is the
/// server's.</summary>
internal sealed partial class ChannelSection : View
{
    private readonly StewardStore store;
    private readonly string id;
    private readonly KeyedPanel rows = new() { Spacing = 14 };
    /// <summary>Counts the numbers typed: the field is empty for the next.</summary>
    private int numbers;
    /// <summary>The person chose to connect it: what to know before is shown, with the button that says they read it.</summary>
    private bool open;

    public ChannelSection(StewardStore store, string id)
    {
        (this.store, this.id) = (store, id);
        Content = Parts.Lined(rows);
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View?.Channels.Rows.FirstOrDefault(c => c.Id == id) is not { } w) return;
        open &= w.State == ChannelState.Off;
        rows.Show(Rows(w));
    }

    private void Open(bool now)
    {
        open = now;
        Draw();
    }

    private IEnumerable<Keyed> Rows(StewardChannel w)
    {
        yield return new("head", (w.State, w.Tone, w.Title, w.Line, w.Connect, open), () => Head(w));
        if (w.State != ChannelState.Binding && w.Problem is { } problem) yield return new("problem", problem, () => ProblemView.Note(problem, store.Root, () => store.ConnectChannel(w)));
        if (w.Binding is { } b)
        {
            if (b.Types) yield return new("number", (b, numbers), () => Number(w, b));
            else yield return new("scan", b, () => Scan(b));
            yield break;
        }
        if (w.Rows.Count > 0) yield return new("rows", w.Rows, () => Parts.Facts([.. w.Rows.Select(r => (r.Label, (UIElement?)Parts.Text(r.Value, Face.Note, wrap: true)))]));
        if (!w.Linked && !open) yield break;
        var notes = w.Linked ? w.Notes : w.Intro;
        yield return new("notes", notes, () => Quiet(notes));
        if (open) yield return new("connect", w.Connect, () => Parts.Line(8, Asks(Parts.Primary, w.Connect, () => store.ConnectChannel(w))));
    }

    private Grid Head(StewardChannel w)
    {
        var connect = w.State switch
        {
            ChannelState.Off => Parts.Plain(open ? w.Cancel : w.Open, () => Open(!open)),
            ChannelState.Lapsed => Asks(Parts.Primary, w.Connect, () => store.ConnectChannel(w)),
            _ => null,
        };
        var end = w.State == ChannelState.Binding ? Asks(Parts.Plain, w.Cancel, () => store.CancelChannel(w)) : w.Linked ? Asks(Parts.Plain, w.Disconnect, () => store.DisconnectChannel(w)) : null;
        var dot = w.Linked ? new Ellipse { Width = 7, Height = 7, Fill = w.Tone.Brush(), VerticalAlignment = VerticalAlignment.Top, Margin = new(0, 7, 0, 0) } : null;
        // The dot stands at the first of the two lines, and goes with them where the buttons are taller.
        var words = Parts.Row(8, 1, dot, Lines.Two(w.Title, w.Line));
        var acts = Parts.Line(8, connect, end);
        (words.VerticalAlignment, acts.VerticalAlignment) = (VerticalAlignment.Center, VerticalAlignment.Center);
        return Parts.Row(8, 0, words, acts);
    }

    private static Button Asks(Func<string, Action, Button> look, string words, Func<Task> run)
    {
        Button button = null!;
        button = look(words, () => _ = StewardParts.Once(button, run));
        return button;
    }

    private static Grid Scan(ChannelBinding b)
    {
        const double Side = 184;
        var code = b.Scan is { } says && QrCode.Of(says) is { } made ? (UIElement)QrView.Of(made, b.ScanLabel, Side)
            : new Grid { Width = Side, Height = Side, Children = { new ProgressRing { Width = 24, Height = 24, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center } } };
        return Parts.Row(18, 1, code, Parts.Column(8, [.. b.Steps.Select(s => Parts.Text(s, color: Theme.Dim, wrap: true))]));
    }

    private StackPanel Number(StewardChannel w, ChannelBinding b)
    {
        var typed = "";
        Button send = null!;
        void Send()
        {
            if (typed.Trim() is { Length: > 0 } number && send.IsEnabled) _ = StewardParts.Once(send, async () =>
            {
                await store.ChannelNumber(w, number);
                numbers++;
                Draw();
            });
        }
        // It says that this is the person: hidden like a key, and nowhere in what the app writes.
        var field = new SecretField(b.Number, "", now =>
        {
            typed = now;
            send.IsEnabled = now.Trim().Length > 0;
        }, b.Number) { Width = 160 };
        field.KeyDown += (_, e) =>
        {
            if (e.Key != Windows.System.VirtualKey.Enter) return;
            e.Handled = true;
            Send();
        };
        send = Parts.Primary(w.Submit, Send);
        send.IsEnabled = false;
        return Parts.Column(8, Parts.Line(8, field, send), Quiet([b.NumberHint]));
    }

    private static StackPanel Quiet(Many<string> lines)
    {
        var column = Parts.Column(4, [.. lines.Select(line => Parts.Text(line, Face.Note, Theme.Faint, wrap: true))]);
        (column.MaxWidth, column.HorizontalAlignment) = (620, HorizontalAlignment.Left);
        return column;
    }
}
