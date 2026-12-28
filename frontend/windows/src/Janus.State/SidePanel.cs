using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the panel beside a conversation can show.</summary>
public abstract record PanelTab
{
    private PanelTab() { }

    /// <summary>One piece of work, or one person: each with the session it is done in.</summary>
    public sealed record Subtask(string Id) : PanelTab;
    public sealed record Member(string Id) : PanelTab;
    public sealed record Changes : PanelTab;
    public sealed record Plan : PanelTab;
    public sealed record Files : PanelTab;
    public sealed record Audit : PanelTab;

    /// <summary>The conversation it shows. The lead's is the one in the middle, which is not shown twice.</summary>
    public SessionTarget? Session => this switch
    {
        Subtask(var id) => new(SessionTarget.Kind.Subtask, id),
        Member(var id) when id != SessionTarget.Lead.Id => new(SessionTarget.Kind.Member, id),
        _ => null,
    };
}

/// <summary>The panel beside the conversation of a task or a chat, for as long as that is open.</summary>
public sealed class SidePanel : Observable
{
    /// <summary>What it shows; null while it is closed.</summary>
    public PanelTab? Open { get; private set => Set(ref field, value); }

    /// <summary>The piece of work or the person opened last: its tab stays beside the others.</summary>
    public PanelTab? Focus { get; private set => Set(ref field, value); }

    /// <summary>It takes the page, the conversation put away.</summary>
    public bool Full { get; set => Set(ref field, value && Open is not null); }

    /// <summary>In a narrow page it lies over the conversation.</summary>
    public bool Covers { get; set; }

    /// <summary>Out of the way of the conversation, where that is under it.</summary>
    public void Uncover()
    {
        Full = false;
        if (Covers) Close();
    }

    public void Show(PanelTab tab)
    {
        if (tab is PanelTab.Subtask or PanelTab.Member) Focus = tab;
        Open = tab;
    }

    /// <summary>Show <paramref name="tab"/>, or close the panel when that is what it shows.</summary>
    public void Toggle(PanelTab tab)
    {
        if (Open == tab) Close();
        else Show(tab);
    }

    public void Close()
    {
        Full = false;
        Open = null;
    }

    /// <summary>Esc: out of the whole page first, then closed. Whether there was anything to leave.</summary>
    public bool Leave()
    {
        if (Open is null) return false;
        if (Full) Full = false;
        else Close();
        return true;
    }
}
