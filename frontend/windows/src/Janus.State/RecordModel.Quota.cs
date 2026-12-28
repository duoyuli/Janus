using Janus.Base;
using Janus.Wire;

namespace Janus.State;

public sealed partial class RecordModel
{
    /// <summary>The Agents out of quota someone waits on, each with how the person means to go on. One that still waits is the same one, with what was picked.</summary>
    public Many<QuotaAnswer> OutOfQuota { get; private set => Set(ref field, value); } = [];

    private Many<QuotaAnswer> Waits(RecordView view) => [.. view.Quota.Select(wait =>
    {
        if (OutOfQuota.FirstOrDefault(a => a.Wait.Key == wait.Key) is not { } had) return new QuotaAnswer(this, wait);
        had.Take(wait, view.Seq);
        return had;
    })];
}
