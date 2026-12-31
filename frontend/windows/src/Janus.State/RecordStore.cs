using Janus.Wire;

namespace Janus.State;

/// <summary>The record the window shows. It is read and followed until another is opened: what the person wrote and began in it is there when they come back from another page.</summary>
public sealed class RecordStore : Base.Observable, IStreamListener
{
    private readonly AppStore root;
    /// <summary>The last one shown, whatever page is there now.</summary>
    private RecordModel? kept;
    private bool seeing;

    public RecordStore(AppStore root)
    {
        this.root = root;
        root.Changed += what =>
        {
            if (what == nameof(AppStore.Screen)) Follow();
            else if (what == nameof(AppStore.WholeProcess))
            {
                kept?.News();
                kept?.Work?.News();
            }
            else if (what is nameof(AppStore.InFront) or nameof(AppStore.ShowingSettings)) See();
        };
        root.Left += page =>
        {
            if (page is not Screen.Record(var id, var owner) || kept?.Id != id || kept.Owner != owner) return;
            kept.Close();
            kept = null;
        };
        root.Inbox.Changed += what => { if (what == nameof(InboxModel.View)) See(); };
        Follow();
    }

    /// <summary>Null while the window shows another page.</summary>
    public RecordModel? Shown { get; private set => Set(ref field, value); }

    private void Follow()
    {
        var wanted = root.Screen as Screen.Record;
        if (wanted is null)
        {
            Shown = null;
            Rest();
            return;
        }
        if (kept is { Gone: false } there && there.Id == wanted.Id && there.Owner == wanted.Owner)
        {
            if (Shown == there) return;
            Shown = there;
            there.Refresh();
            there.Look();
            See();
            return;
        }
        kept?.Close();
        var opened = new RecordModel(root, wanted.Id, wanted.Owner);
        if (kept?.Of(opened.Id) is { } had) opened.TakeDrafts(had);
        Shown = kept = opened;
        opened.Changed += what =>
        {
            if (what == nameof(RecordModel.Loaded))
            {
                if (Shown == opened) opened.Look();
                See();
            }
            else if (what == nameof(RecordModel.Gone)) Rest();
        };
        _ = opened.Follow();
    }

    /// <summary>One that no longer exists is not asked for while nobody looks at it. What was written in it stays, for the task a chat became.</summary>
    private void Rest()
    {
        if (Shown is null && kept is { Gone: true }) kept.Close();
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

    /// <summary>The lists show it differently: it may have changed with no event of its own. Whether a Loop works hangs on 项目主控 and its Agent, and its session says so.</summary>
    Task IStreamListener.Heard(IReadOnlyList<StreamNotice> notices)
    {
        foreach (var id in notices.OfType<StreamNotice.Run>().Select(n => n.Id).Distinct()) kept?.Heard(id);
        if (kept is { View.Loop: true } loop && notices.Any(n => n is StreamNotice.Thing(StreamNotice.Things.Employees) or StreamNotice.Agent)) loop.News();
        return Task.CompletedTask;
    }

    Task IStreamListener.ReadAll()
    {
        kept?.Refresh();
        return Task.CompletedTask;
    }

    internal void Close() => kept?.Close();
}
