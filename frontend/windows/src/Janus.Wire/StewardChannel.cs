using Janus.Base;

namespace Janus.Wire;

/// <summary>How a chat app is connected to the steward (`ChannelState` of the Mac app). One this app does not know reads as not connected.</summary>
public enum ChannelState { Off, Binding, Connected, Lapsed }

/// <summary>The chat apps the person can talk to the steward in (`channels_view`, `backend/crates/janus-steward/src/channels/view.rs`).</summary>
public sealed class StewardChannels(Json j) : Served(j)
{
    /// <summary>What the steward's page says of them in its bar, and that one lapsed.</summary>
    public (string Text, bool Lapsed) Bar { get; } = (j["bar"]["text"].Str, j["bar"]["lapsed"].Truthy);
    /// <summary>What is true of every one of them.</summary>
    public string Line { get; } = j["line"].Str;
    /// <summary>The one in sight as the person comes to them.</summary>
    public string First { get; } = j["first"].Str;
    /// <summary>In the order they are always listed in.</summary>
    public Many<StewardChannel> Rows { get; } = [.. j["rows"].Array.Select(r => new StewardChannel(r))];
    /// <summary>Where what nobody asked for goes; null with no chat app connected.</summary>
    public ChannelPush? Push { get; } = j["push"].IsNull ? null : ChannelPush.Of(j["push"]);
}

/// <summary>Which chat app gets what nobody asked for.</summary>
/// <param name="Choices">Those to pick from; empty with only one connected.</param>
public sealed record ChannelPush(string Label, string Line, string To, string Name, Many<(string Id, string Name)> Choices)
{
    public static ChannelPush Of(Json j) => new(j["label"].Str, j["line"].Str, j["value"].Str, j["name"].Str, [.. j["choices"].Array.Select(c => (c["value"].Str, c["label"].Str))]);
}

/// <summary>How a chat app stands, on its tab: a dot, and what it means.</summary>
public sealed record ChannelMark(Tone Tone, string Label);

/// <summary>A way to connect a chat app: how to come by what it asks for, the lines to fill in, and the button that begins and says they read what to know before.</summary>
public sealed record ChannelWay(string Id, string Name, Many<string> Guide, Many<ChannelInput> Inputs, string Button)
{
    public static ChannelWay Of(Json j) => new(j["id"].Str, j["name"].Str, [.. j["guide"].Strings], [.. j["inputs"].Array.Select(ChannelInput.Of)], j["button"].Str);
}

/// <summary>A line to fill in to connect.</summary>
/// <param name="Choices">What may be picked; empty for a line to type.</param>
public sealed record ChannelInput(string Key, string Label, string Placeholder, bool Secret, Many<(string Id, string Name)> Choices)
{
    public static ChannelInput Of(Json j) => new(j["key"].Str, j["label"].Str, j["placeholder"].Str, j["secret"].Truthy, [.. j["choices"].Array.Select(c => (c["value"].Str, c["label"].Str))]);
}

/// <summary>A chat app and the steward: where the connection stands, in the server's words.</summary>
public sealed class StewardChannel(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Name { get; } = j["name"].Str;
    public ChannelState State { get; } = j["state"].Named(ChannelState.Off);
    /// <summary>It was connected, whether it still holds or not.</summary>
    public bool Linked => State is ChannelState.Connected or ChannelState.Lapsed;
    /// <summary>Null while it is not connected.</summary>
    public ChannelMark? Mark { get; } = j["mark"].IsNull ? null : new(j["mark"]["tone"].Named(Tone.Gray), j["mark"]["label"].Str);
    public string Title { get; } = j["title"].Str;
    public string Line { get; } = j["line"].Str;
    /// <summary>What to know before connecting.</summary>
    public Many<string> Intro { get; } = [.. j["intro"].Strings];
    public Problem? Problem { get; } = Problem.Of(j["problem"]);
    /// <summary>What connecting is at; null while it is not under way.</summary>
    public ChannelBinding? Binding { get; } = j["binding"].IsNull ? null : ChannelBinding.Of(j["binding"]);
    /// <summary>What opens what to know and fill in before connecting.</summary>
    public string Open { get; } = j["open"].Str;
    /// <summary>The ways to connect it, the plain one first.</summary>
    public Many<ChannelWay> Ways { get; } = [.. j["ways"].Array.Select(ChannelWay.Of)];
    /// <summary>The way with this id, the plain one when it is none of them.</summary>
    public ChannelWay? Way(string? id) => Ways.FirstOrDefault(o => o.Id == id) ?? (Ways is [var plain, ..] ? plain : null);
    /// <summary>Whether connecting the way with this id begins with something to pick or fill in.</summary>
    public bool Chooses(string? id) => Ways.Count > 1 || Way(id) is { Inputs.Count: > 0 };
    public string Cancel { get; } = j["cancel"].Str;
    public string Submit { get; } = j["submit"].Str;
    public string Disconnect { get; } = j["disconnect"].Str;
    /// <summary>What is asked before it is disconnected.</summary>
    public (string Title, string Text, string Ok) Asks { get; } = (j["confirm"]["title"].Str, j["confirm"]["text"].Str, j["confirm"]["ok"].Str);
}

/// <summary>Connecting: a code to scan, a link to open or words to send, the number the phone shows to type, or the account to confirm.</summary>
/// <param name="Types">It waits for the number.</param>
/// <param name="Scan">What the code to scan says; null until there is one.</param>
/// <param name="Link">What does the same opened on this computer; null where nothing does.</param>
/// <param name="Say">The words to send the bot; null where there are none.</param>
/// <param name="Confirm">What says the account that answered is the person's; null until one did.</param>
public sealed record ChannelBinding(bool Types, string? Scan, string ScanLabel, (string Label, string Url)? Link, (string Label, string Text)? Say, string? Confirm, Many<string> Steps, string Number, string NumberHint)
{
    public static ChannelBinding Of(Json j) => new(j["step"].Str == "code", j["qr"].String, j["qrLabel"].Str, j["link"].IsNull ? null : (j["link"]["label"].Str, j["link"]["url"].Str),
        j["say"].IsNull ? null : (j["say"]["label"].Str, j["say"]["text"].Str), j["who"]["confirm"].String, [.. j["steps"].Strings], j["codePlaceholder"].Str, j["codeHint"].Str);
}
