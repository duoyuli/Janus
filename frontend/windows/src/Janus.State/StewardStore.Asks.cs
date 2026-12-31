using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the work the steward hears back from asks: answered in its conversation, for the record it comes from.</summary>
public sealed partial class StewardStore
{
    /// <summary>What the person writes on those requests and which answers are on their way.</summary>
    public Asks Asks => field ??= new(new Desk(this));

    /// <summary>How often the view was read: what an answer brought is on the page once it was read after it.</summary>
    private int reads;

    private void Took(Loadable<StewardView> read)
    {
        Read = read;
        if (read.Value is not { } view) return;
        Asks.Show(view.Cards, ++reads);
        KeepBrief();
        KeepPicks();
    }

    /// <summary>The steward's conversation, as the place its requests are answered in: none of them is its own.</summary>
    private sealed class Desk(StewardStore store) : IRecord
    {
        public AppStore Root => store.Root;
        public string Path => "/api/steward";
        public string Folder => "";
        public (string Id, string Name)? Project => null;
        public Crew? CrewNow => null;
        public Action<int>? Audited => null;
        public Speaker Who(string member) => new(new("", store.Name, Hue.Grey, false, null), Leads: false);
        public Task<bool> Act(Json body) => Task.FromResult(false);
        public Task<bool> ActOn(IElsewhere to, Json body) => Root.ActOn(to, body, store.Load);
        public void OpenSession(SessionTarget session) { }
    }
}
