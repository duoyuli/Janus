using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The conversations with Agents kept whole for the steward to look up: finding one, and deleting it.</summary>
public sealed partial class StewardStore
{
    public Loadable<KeptList> Kept { get; private set => Set(ref field, value); } = new Loadable<KeptList>.Idle();

    /// <summary>What the person looks for among them.</summary>
    public string KeptWords { get; private set; } = "";

    /// <summary>Look for <paramref name="words"/>. While the person types, only the last of it is asked.</summary>
    public async Task FindKept(string words)
    {
        KeptWords = words;
        await Task.Delay(250);
        if (KeptWords == words) await LoadKept();
    }

    /// <summary>Read the first <paramref name="most"/> of them; 0 for a page.</summary>
    public Task LoadKept(int most = 0) =>
        Root.Load("steward kept", $"/api/steward/sessions?most={most}&words={Api.Q(KeptWords)}", L.Text("没读到存下的会话"), () => Kept, r => Kept = r, j => new KeptList(j));

    /// <summary>Delete what was kept of one, once the person said so; the Agent's own record stays.</summary>
    public async Task DropKept(KeptSession session)
    {
        if (!await Root.Services.Effects.Ask(new(L.Text($"删除存下的「{session.Title}」？"), L.Text("管家以后查不到它，也不会再读它。Agent 自己的会话记录不受影响。"), L.Text("删除")))) return;
        var shown = Kept.Value?.Rows.Count ?? 0;
        await Change(api => api.Delete($"/api/steward/sessions/{session.N}"), L.Text("没删掉"));
        await LoadKept(shown);
    }
}
