using Janus.Wire;

namespace Janus.State;

/// <summary>The agents an agent handed work to by itself: each has a page of its own beside the conversation, read from its agent and never written to.</summary>
public sealed partial class RecordModel
{
    /// <summary>The record a subagent works in, and which it is there, for the page of one; null for a record itself. What is its record's (its files, its pictures) is asked for there.</summary>
    private readonly RecordModel? host;
    private readonly string? child;

    /// <summary>How far the one shown had got when it was last read; null once it is not at work.</summary>
    private int? far;

    private RecordModel(RecordModel host, string child) : this(host.root, host.Id, host.Owner) => (this.host, this.child) = (host, child);

    /// <summary>Where the record and its view are read.</summary>
    private string Reads => child is null ? Path : $"{Path}/subagents/{Api.Q(child)}";

    /// <summary>The one in the panel; null while there is none.</summary>
    public RecordModel? Subagent { get; private set => Set(ref field, value); }

    /// <summary>Open all that <paramref name="line"/>'s did beside the conversation; from another's page, as one more on the way there.</summary>
    public void Open(Line.Subagent line)
    {
        var panel = (host ?? this).Panel;
        panel.Show(new PanelTab.Subagent(line.Id, line.Name, host is null ? null : panel.Open as PanelTab.Subagent));
    }

    private void ShowSubagent(PanelTab.Subagent? tab)
    {
        if (Subagent?.child == tab?.Id) return;
        Subagent?.Close();
        if (tab is null || closed.IsCancellationRequested)
        {
            Subagent = null;
            return;
        }
        far = Far(tab.Id);
        var opened = new RecordModel(this, tab.Id);
        Subagent = opened;
        _ = opened.Follow();
    }

    /// <summary>It did more, or is done: its page is read again, at the pace of any page.</summary>
    private void ReadSubagentOn()
    {
        if (Subagent is not { child: { } id } shown) return;
        var now = Far(id);
        if (now == far) return;
        far = now;
        shown.News();
    }

    private int? Far(string id) => previews.Values.Select(p => p.Preview?.Subagents[id]["moved"].Int).FirstOrDefault(moved => moved is not null);
}
