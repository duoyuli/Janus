using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Which of a project's memories its page lists: those of a part, with every word of <paramref name="Query"/> in them.</summary>
public sealed record MemoryFilter(MemoryFilter.Part In, string Query = "")
{
    /// <summary>All of them, the ones that need checking, or those of one kind.</summary>
    public readonly record struct Part(string? Kind, bool Attention = false)
    {
        public static readonly Part All = new(null), ToCheck = new(null, true);
    }

    public static readonly MemoryFilter Everything = new(Part.All);

    public Many<Memory> Listed(ProjectMemory of)
    {
        var words = Query.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        static bool Says(string text, string word) => CultureInfo.CurrentCulture.CompareInfo.IndexOf(text, word, CompareOptions.IgnoreCase) >= 0;
        return [.. of.All.Where(m => (In.Attention ? m.Attention is not null : In.Kind is null || m.KindId == In.Kind)
            && words.All(w => Says(m.Title, w) || Says(m.Hook, w) || Says(m.Body, w)))];
    }

    /// <summary>The parts to pick from: the kinds as the server lists them, and the ones to check only while there are any.</summary>
    public Many<(Part Part, string Title)> Parts(ProjectMemory of)
    {
        var check = of.All.Count(m => m.Attention is not null);
        return [(Part.All, L.Text($"全部 {of.All.Count}")), .. of.Kinds.Select(k => (new Part(k.Id), k.Label)),
            .. check > 0 || In.Attention ? [(Part.ToCheck, L.Text($"需要核对 {check}"))] : Array.Empty<(Part, string)>()];
    }
}

/// <summary>A memory as it is rewritten in its form.</summary>
public sealed record MemoryDraft(string Kind, string Title, string Hook, string Body)
{
    public static MemoryDraft Of(Memory m) => new(m.KindId, m.Title, m.Hook, m.Body);

    /// <summary>Why it cannot be saved; null when it can.</summary>
    public string? Missing => new[] { Title, Hook, Body }.Any(string.IsNullOrWhiteSpace) ? L.Text("标题、摘要和正文都要写") : null;

    public Json Json => Json.Of(("kind", Kind), ("title", Title), ("hook", Hook), ("body", Body));
}
