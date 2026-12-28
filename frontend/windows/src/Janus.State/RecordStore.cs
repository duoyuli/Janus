using Janus.Wire;

namespace Janus.State;

/// <summary>The record the window shows, read and followed for as long as it does.</summary>
public sealed class RecordStore : Base.Observable, IStreamListener
{
    private readonly AppStore root;

    public RecordStore(AppStore root)
    {
        this.root = root;
        root.Changed += what =>
        {
            if (what == nameof(AppStore.Screen)) Follow();
            else if (what == nameof(AppStore.WholeProcess)) Shown?.News();
        };
        Follow();
    }

    /// <summary>Null while the window shows another page.</summary>
    public RecordModel? Shown { get; private set => Set(ref field, value); }

    private void Follow()
    {
        var wanted = root.Screen as Screen.Record;
        if (wanted is not null && Shown?.Id == wanted.Id && Shown.Owner == wanted.Owner) return;
        Shown?.Close();
        var opened = wanted is null ? null : new RecordModel(root, wanted.Id, wanted.Owner);
        if (opened is not null && Shown is { } was && was.Id == opened.Id) opened.TakeDrafts(was);
        Shown = opened;
        if (opened is not null) _ = opened.Follow();
    }

    /// <summary>The lists show it differently: it may have changed with no event of its own.</summary>
    Task IStreamListener.Heard(StreamNotice notice)
    {
        if (notice is StreamNotice.Run { Id: var id } && Shown?.Id == id) Shown.News();
        return Task.CompletedTask;
    }

    Task IStreamListener.ReadAll()
    {
        Shown?.Refresh();
        return Task.CompletedTask;
    }

    internal void Close() => Shown?.Close();
}
