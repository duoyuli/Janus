using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The digital employees a chat proposed, for the person to save. The draft outlives the sheet: one closed before Create comes back as it was left, while the proposal is the same.</summary>
public sealed record ProposalSheet(ProposalDraft Draft) : Sheet($"proposal:{Draft.Chat}:{Draft.Proposal["proposal"]}");

/// <summary>What the person makes of a proposal: which of them are ticked, what is changed of some before they are saved, and the Agent the new ones will run on.</summary>
/// <param name="proposal">As the service has it (`GET /api/chats/{id}/proposal`).</param>
public sealed class ProposalDraft(string chat, Json proposal, string agent) : Observable
{
    private readonly HashSet<string> picked = [.. proposal["employees"].Array.Where(e => !e["existing"].Truthy && !Gone(e)).Select(Number)];
    private readonly Dictionary<string, Json> edits = [];

    public string Chat { get; } = chat;
    public Json Proposal { get; private set => Set(ref field, value); } = proposal;
    public string Agent { get; set => Set(ref field, value); } = agent;

    /// <summary>The same proposal as the service has it now: a name may have been taken since, or someone it changes deleted. What the person ticked and wrote stays, but for what can no longer be saved.</summary>
    internal void Read(Json now)
    {
        Proposal = now;
        if (picked.RemoveWhere(n => !Employees.Any(e => Number(e) == n && !Gone(e))) > 0) Tell(nameof(Picks));
    }

    /// <summary>The one clicked on the chat's card: the sheet opens there.</summary>
    public string? Focus { get; set; }

    public IReadOnlyList<Json> Employees => Proposal["employees"].Array;

    /// <summary>Its number in the proposal: what the person ticks.</summary>
    public static string Number(Json employee) => employee["n"].Str;

    /// <summary>It changes a saved one, rather than being new.</summary>
    public static bool Changes(Json employee) => !employee["change"].IsNull;

    /// <summary>It changes one that was deleted since: it cannot be saved.</summary>
    public static bool Gone(Json employee) => Changes(employee) && employee["change"]["was"].IsNull;

    /// <summary>The instructions it has now, when the change gives it others.</summary>
    public static string? WasPrompt(Json employee) => employee["change"]["fields"].Strings.Contains("instructions") ? employee["change"]["was"]["prompt"].Str : null;

    public bool AnyChange => Employees.Any(Changes);
    public bool AnyNew => Employees.Any(e => !Changes(e));

    /// <summary>The numbers ticked, in the order proposed.</summary>
    public Many<string> Picks => [.. Employees.Select(Number).Where(picked.Contains)];

    public void Pick(string n, bool on)
    {
        if (on ? picked.Add(n) : picked.Remove(n)) Tell(nameof(Picks));
    }

    /// <summary>One as proposed, in the fields the person may change.</summary>
    private static Json Fields(Json e) => Json.Of(("name", e["name"].Str), ("duty", e["duty"].Str), ("group", e["group"].Str), ("lead", e["lead"].Truthy), ("prompt", e["prompt"].Str));

    /// <summary>One as it will be saved: as the person has it, else as proposed.</summary>
    public Json Now(Json e) => edits.GetValueOrDefault(Number(e)) ?? Fields(e);

    public bool Editing(string n) => edits.ContainsKey(n);
    public bool Edited(Json e) => Now(e) != Fields(e);

    /// <summary>Open one to be changed; or let go of what was changed.</summary>
    public void Edit(Json e, bool on)
    {
        if (on) edits.TryAdd(Number(e), Fields(e));
        else edits.Remove(Number(e));
        Tell(nameof(Edits));
    }

    public void Put(string n, string field, Json value)
    {
        edits[n] = edits[n].With(field, value);
        Tell(nameof(Edits));
    }

    public Json Edits => Json.Map(edits);
}

public sealed partial class AppStore
{
    private readonly Dictionary<string, ProposalDraft> proposals = [];
    private int proposalAsks;

    /// <summary>Open the sheet on proposal <paramref name="proposal"/> (its event's number) of a chat, as the service has it now. One already acted on or replaced since its card was drawn does not
    /// open, nor does a click overtaken by a later one, or by the person going elsewhere.</summary>
    /// <param name="edit">The one clicked on the card, opened to be changed.</param>
    public async Task OpenProposal(string chat, int proposal, string? edit = null)
    {
        var (ask, from) = (++proposalAsks, Screen);
        Json now;
        try { now = await Api.Get($"/api/chats/{Api.Q(chat)}/proposal"); }
        catch (ApiException e)
        {
            // Not read: say why, not that it was taken care of.
            if (ask == proposalAsks) Fail(e, L.Text("打不开这一批数字员工"), retry: () => OpenProposal(chat, proposal, edit));
            return;
        }
        if (ask != proposalAsks || Screen != from) return;
        if (now["proposal"].Int != proposal)
        {
            Show(L.Text("这一批数字员工已经处理过，或者被新的一批替换了"));
            return;
        }
        if (proposals.GetValueOrDefault(chat) is { } draft && draft.Proposal["proposal"] == now["proposal"]) draft.Read(now);
        else proposals[chat] = draft = new(chat, now, WorkingAgent);
        draft.Focus = edit;
        if (edit is not null && draft.Employees.FirstOrDefault(e => ProposalDraft.Number(e) == edit) is { } one) draft.Edit(one, on: true);
        Show(new ProposalSheet(draft));
    }

    /// <summary>Whether a name is one of the digital employees' already.</summary>
    public bool Named(string name) => Employees.Any(e => e.Name == name.Trim());

    /// <summary>Save those ticked, with the person's changes: the new ones created, the changes made to those they name. Closes the sheet and says so when it worked.</summary>
    public async Task CreateProposed(ProposalDraft draft)
    {
        var body = Json.Of(("proposal", draft.Proposal["proposal"]), ("picks", Json.List(draft.Picks.Select(n => (Json)n))), ("edits", draft.Edits), ("agent", draft.Agent));
        if (await Mutate(a => a.Post($"/api/chats/{Api.Q(draft.Chat)}/proposal", body), then: LoadSetup) is not { } made) return;
        Forget(draft.Chat, draft.Proposal["proposal"]);
        if (Sheet is ProposalSheet open && open.Draft == draft) CloseSheet();
        var n = made.Array.Count;
        Show(draft.AnyChange ? L.Text($"已保存 {n} 位数字员工，在「设置 › 数字员工和团队」里可以改") : L.Text($"已创建 {n} 位数字员工，在「设置 › 数字员工和团队」里可以改"));
    }

    /// <summary>Create none of proposal <paramref name="proposal"/> of a chat.</summary>
    public async Task DeclineProposal(string chat, int proposal)
    {
        if (await Mutate(a => a.Post($"/api/chats/{Api.Q(chat)}/proposal/decline", Json.Of(("proposal", proposal)))) is not null) Forget(chat, proposal);
    }

    private void Forget(string chat, Json proposal)
    {
        if (proposals.GetValueOrDefault(chat)?.Proposal["proposal"] == proposal) proposals.Remove(chat);
    }
}
