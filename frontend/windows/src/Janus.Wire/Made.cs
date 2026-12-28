using Janus.Base;

namespace Janus.Wire;

/// <summary>A document an agent wrote.</summary>
/// <param name="Folder">Where it is, with `~`.</param>
public sealed record WrittenDoc(string Path, string Name, string Folder);

/// <summary>What the work of a record wrote (`page.inspector` of its view). Files only read are not in it.</summary>
/// <param name="Pages">The pages the lead published.</param>
/// <param name="Documents">Those handed over, then those that are not yet.</param>
/// <param name="Files">Each subtask's own.</param>
public sealed record Made(Many<ArtifactLine> Pages, Many<WrittenDoc> Documents, Many<Output> Files)
{
    public static Made Of(RecordView view)
    {
        var (page, all) = (view.Json["page"], view.Json["page"]["inspector"]);
        return new([.. page["changes"]["reports"].Array.Select(r => new ArtifactLine(r))],
            [.. all["delivered"].Array.Concat(all["written"].Array).Select(d => new WrittenDoc(d["path"].Str, d["name"].Str, d["dir"].Str))],
            [.. all["files"].Array.Select(o => new Output(o))]);
    }

    public bool None => Pages.Count + Documents.Count + Files.Count == 0;
}
