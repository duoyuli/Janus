using Janus.Base;
using Janus.Wire;

namespace Janus.State;

public sealed partial class AppStore
{
    /// <summary>When schedule <paramref name="cron"/> comes round next, as the server reads and words it (「接下来：今天 09:00 ·」「…」, each time a piece that stays on one line), or why it is not a schedule.</summary>
    public async Task<(Many<string> Next, string? Wrong)> Upcoming(string cron)
    {
        try { return ([.. (await Api.Get($"/api/loops/schedule?cron={Api.Q(cron)}"))["upcoming"].Strings], null); }
        catch (ApiException e) { return ([], e.Status > 0 ? e.Message : Problem.Of(e).Title); }
    }
}
