using Janus.Base;

namespace Janus.Wire;

/// <summary>How the person's WeChat is connected to the steward (`WechatState` of the Mac app). One this app does not know reads as not connected.</summary>
public enum WechatState { Off, Binding, Connected, Lapsed }

/// <summary>The person's WeChat and the steward: where the connection stands, in the server's words (`wechat_view`, `backend/crates/janus-steward/src/wechat/mod.rs`).</summary>
public sealed class StewardWechat(Json j) : Served(j)
{
    public WechatState State { get; } = j["state"].Named(WechatState.Off);
    /// <summary>It was connected, whether it still holds or not.</summary>
    public bool Linked => State is WechatState.Connected or WechatState.Lapsed;
    public Tone Tone { get; } = j["tone"].Named(Tone.Gray);
    public string Title { get; } = j["title"].Str;
    public string Line { get; } = j["line"].Str;
    /// <summary>What to know before connecting.</summary>
    public Many<string> Intro { get; } = [.. j["intro"].Strings];
    public Problem? Problem { get; } = Problem.Of(j["problem"]);
    /// <summary>What connecting is at; null while it is not under way.</summary>
    public WechatBinding? Binding { get; } = j["binding"].IsNull ? null : WechatBinding.Of(j["binding"]);
    public Many<(string Label, string Value)> Rows { get; } = [.. j["rows"].Array.Select(r => (r["label"].Str, r["value"].Str))];
    /// <summary>What to know once connected: what happens next where it lapsed, whose answers go where, what else is sent.</summary>
    public Many<string> Notes { get; } = [.. new[] { j["note"].Str, j["about"]["text"].Str, j["otherRuns"].Str }.Where(s => s.Length > 0)];
    public string Connect { get; } = j["button"].Str;
    public string Cancel { get; } = j["cancel"].Str;
    public string Submit { get; } = j["submit"].Str;
    public string Disconnect { get; } = j["disconnect"].Str;
    /// <summary>What is asked before it is disconnected.</summary>
    public (string Title, string Text, string Ok) Asks { get; } = (j["confirm"]["title"].Str, j["confirm"]["text"].Str, j["confirm"]["ok"].Str);
}

/// <summary>Connecting: a code to scan, or the number the phone shows to type.</summary>
/// <param name="Types">It waits for the number.</param>
/// <param name="Scan">What the code to scan says; null until there is one.</param>
public sealed record WechatBinding(bool Types, string? Scan, string ScanLabel, Many<string> Steps, string Number, string NumberHint)
{
    public static WechatBinding Of(Json j) => new(j["step"].Str == "code", j["qr"].String, j["qrLabel"].Str, [.. j["steps"].Strings], j["codePlaceholder"].Str, j["codeHint"].Str);
}
