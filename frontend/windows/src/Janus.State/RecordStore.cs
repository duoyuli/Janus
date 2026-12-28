using Janus.Wire;

namespace Janus.State;

/// <summary>The record the window shows, read and followed for as long as it does.</summary>
public sealed class RecordStore : Base.Observable, IStreamListener
{
    private readonly AppStore root;
    private bool seeing;

    public RecordStore(AppStore root)
    {
        this.root = root;
        root.Changed += what =>
        {
            if (what == nameof(AppStore.Screen)) Follow();
            else if (what == nameof(AppStore.WholeProcess)) Shown?.News();
            else if (what is nameof(AppStore.InFront) or nameof(AppStore.ShowingSettings)) See();
        };
        root.Inbox.Changed += what => { if (what == nameof(InboxModel.View)) See(); };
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
        if (opened is null) return;
        opened.Changed += what => { if (what == nameof(RecordModel.Loaded)) See(); };
        _ = opened.Follow();
    }

    /// <summary>The task the person has before them delivered: its page shows the delivery, so what the inbox says of it has been seen and goes. What still waits on them there (a question,
    /// a result off their branch) stays.</summary>
    private async void See()
    {
        if (seeing || !root.InFront || root.ShowingSettings || Shown is not { Loaded: true } shown) return;
        if (root.Inbox.View.Pending.FirstOrDefault(e => e.Delivered && e.Record == shown.Id) is not { } entry) return;
        seeing = true;
        try { await root.Inbox.See(entry); }
        catch (OperationCanceledException) { /* The service is gone. */ }
        finally { seeing = false; }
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
