namespace Janus.Base;

/// <summary>Whose a record is (`LogOwner`): it says where it is read and acted on, `/api/runs/{id}` or `/api/solos/{id}`. A value
/// this app does not know reads as a run.</summary>
public enum Owner { Run, Solo }

public static class Owners
{
    public static Owner Of(string raw) => raw == "solo" ? Owner.Solo : Owner.Run;

    /// <summary>Where record <paramref name="id"/> is.</summary>
    public static string Path(this Owner owner, string id) => $"/api/{(owner == Owner.Solo ? "solos" : "runs")}/{Uri.EscapeDataString(id)}";
}

/// <summary>The colors people come in, and the grey of an Agent itself (`janus_model::employee::hue`). Whose is which is the
/// server's to say; how each looks is `Theme`'s.</summary>
public enum Hue { Grey, Blue, Green, Orange, Violet, Cyan, Pink, Yellow }

/// <summary>Display tones shared by pills, dots and event icons.</summary>
public enum Tone { Gray, Blue, Green, Amber, Red, Violet }

/// <summary>Someone who does the work, as every page shows them: a digital employee, or an Agent itself with its kind's mark
/// (<paramref name="AgentKind"/>).</summary>
public sealed record Person(string Id, string Name, Hue Hue, bool Picture, string? AgentKind)
{
    public static Person Of(Json j) => new(j["id"].Str, j["name"].Str, j["hue"].Named(Hue.Grey), j["avatar"].Truthy,
        j["agentKind"].String is { Length: > 0 } kind ? kind : null);
}

public static class JsonNames
{
    /// <summary>The value of an enum the server names by its own spelling; <paramref name="otherwise"/> for one this app
    /// does not know.</summary>
    public static T Named<T>(this Json j, T otherwise) where T : struct, Enum =>
        j.String is { Length: > 0 } name && char.IsLetter(name[0]) && Enum.TryParse<T>(name, ignoreCase: true, out var known) ? known : otherwise;
}
