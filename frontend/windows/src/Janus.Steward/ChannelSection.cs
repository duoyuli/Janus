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
    /// <summary>Counts the picks the server did not take: the field goes back to what is saved.</summary>
    private int refused;

    public ChannelsSection(StewardStore store)
    {
        this.store = store;
        Content = channels;
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View is not { } view) return;
        channels.Show([
            .. view.Channels.Rows.Select(c => new Keyed(c.Id, null, () => new ChannelSection(store, c.Id))),
            .. view.Channels.Push is { } push ? [new Keyed("push", (push, refused), () => Push(push))] : Array.Empty<Keyed>(),
        ]);
    }

    /// <summary>Which chat app gets what nobody asked for: picked where several are connected.</summary>
    private Border Push(ChannelPush push) => Parts.Setting(push.Label, push.Line,
        push.Choices.Count == 0 ? Parts.Text(push.Name, color: Theme.Dim) : new ChoiceField(push.Label, [.. push.Choices.Select(c => new Option(c.Id, c.Name))], push.To, Pick));

    private async void Pick(string channel)
    {
        if (await store.Save(("pushTo", channel))) return;
        refused++;
        Draw();
    }
}

/// <summary>One chat app: connect a bot of the person's to the steward: what to know before, what to fill in, the code to scan, the number the phone may ask for or the account to confirm, then how the connection stands. Every word is the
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
    /// <summary>The way to connect it they chose, and what they filled in for it, by each line's key: kept while it did not connect.</summary>
    private string? way;
    private readonly Dictionary<string, string> given = [];

    public ChannelSection(StewardStore store, string id)
    {
        (this.store, this.id) = (store, id);
        Content = Parts.Lined(rows);
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View?.Channels.Rows.FirstOrDefault(c => c.Id == id) is not { } w) return;
        open &= w.State is ChannelState.Off or ChannelState.Lapsed;
        if (w.State == ChannelState.Connected)
        {
            way = null;
            given.Clear();
        }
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
        if (w.State != ChannelState.Binding && w.Problem is { } problem)
        {
            // One still connected goes on by itself, and connecting it again is refused.
            Func<Task>? again = w.State == ChannelState.Connected ? null : () => Again(w);
            yield return new("problem", (problem, w.State), () => ProblemView.Note(problem, store.Root, again));
        }
        if (w.Binding is { } b)
        {
            if (b.Confirm is { } confirm) yield return new("confirm", b, () => Parts.Line(8, Asks(Parts.Primary, confirm, () => store.ConfirmChannel(w))));
            else if (b.Types) yield return new("number", (b, numbers), () => Number(w, b));
            else yield return new("scan", b, () => Scan(b));
            yield break;
        }
        if (w.Rows.Count > 0) yield return new("rows", w.Rows, () => Parts.Facts([.. w.Rows.Select(r => (r.Label, (UIElement?)Parts.Text(r.Value, Face.Note, wrap: true)))]));
        if (!w.Linked && !open) yield break;
        var notes = w.Linked ? w.Notes : w.Intro;
        yield return new("notes", notes, () => Quiet(notes));
        if (open && Way(w) is { } now) yield return new("connect", (now, w.Ways), () => Connecting(w, now));
    }

    /// <summary>The way to connect it they chose, the plain one until they do.</summary>
    private ChannelWay? Way(StewardChannel w) => w.Ways.FirstOrDefault(o => o.Id == way) ?? (w.Ways is [var plain, ..] ? plain : null);

    /// <summary>Connect again after it did not, the way they chose: with something to fill in first, that is shown.</summary>
    private async Task Again(StewardChannel w)
    {
        if (Way(w) is { Inputs.Count: > 0 }) Open(true);
        else await store.ConnectChannel(w);
    }

    /// <summary>A way to connect it: how to come by what it asks for, the lines to fill in, the button that begins, and the other ways there are.</summary>
    private StackPanel Connecting(StewardChannel w, ChannelWay now)
    {
        var begin = Asks(Parts.Primary, now.Button, () => store.ConnectChannel(w, now, now.Inputs.Where(i => given.ContainsKey(i.Key)).ToDictionary(i => i.Key, i => given[i.Key].Trim())));
        void Ready() => begin.IsEnabled = now.Inputs.All(i => i.Choices.Count > 0 || given.GetValueOrDefault(i.Key, "").Trim().Length > 0);
        void Typed(string key, string value)
        {
            given[key] = value;
            Ready();
        }
        UIElement Line(ChannelInput i)
        {
            var value = given.GetValueOrDefault(i.Key, "");
            return i.Choices.Count > 0 ? new ChoiceField(i.Label, [.. i.Choices.Select(c => new Option(c.Id, c.Name))], value.Length > 0 ? value : i.Choices[0].Id, v => Typed(i.Key, v))
                : i.Secret ? new SecretField(i.Label, value, v => Typed(i.Key, v), i.Placeholder)
                : new TextField(i.Label, value, v => Typed(i.Key, v), i.Placeholder);
        }
        Ready();
        var others = w.Ways.Where(o => o.Id != now.Id).Select(o => Parts.Plain(o.Name, () =>
        {
            way = o.Id;
            Draw();
        }));
        var column = Parts.Column(14, [
            now.Guide.Count > 0 ? Parts.Column(6, [.. now.Guide.Select(s => Parts.Text(s, color: Theme.Dim, wrap: true))]) : null,
            .. now.Inputs.Select(i => Parts.FormField(i.Label, Line(i))),
            Parts.Line(8, [begin, .. others]),
        ]);
        (column.MaxWidth, column.HorizontalAlignment) = (620, HorizontalAlignment.Left);
        return column;
    }

    private Grid Head(StewardChannel w)
    {
        var connect = w.State switch
        {
            ChannelState.Off or ChannelState.Lapsed when w.Connect.Length == 0 => Parts.Plain(open ? w.Cancel : w.Open, () => Open(!open)),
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

    private Grid Scan(ChannelBinding b)
    {
        const double Side = 184;
        var code = b.Scan is { } says && QrCode.Of(says) is { } made ? (UIElement?)QrView.Of(made, b.ScanLabel, Side)
            : new Grid { Width = Side, Height = Side, Children = { new ProgressRing { Width = 24, Height = 24, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center } } };
        // Words to send alone need no code.
        if (b.Scan is null && b.Say is not null) code = null;
        var say = b.Say is { } words ? Parts.Line(8, Parts.Named(Parts.Text(words.Text, Face.Heading), words.Label), Parts.Plain(L.Text("复制"), () => store.Root.Copy(words.Text))) : null;
        var link = b.Link is { } at && Uri.TryCreate(at.Url, UriKind.Absolute, out var url) ? Parts.Plain(at.Label, () => store.Root.Services.Effects.Open(url)) : null;
        if (link is not null) link.HorizontalAlignment = HorizontalAlignment.Left;
        return Parts.Row(18, 1, code, Parts.Column(8, [say, link, .. b.Steps.Select(s => Parts.Text(s, color: Theme.Dim, wrap: true))]));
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
