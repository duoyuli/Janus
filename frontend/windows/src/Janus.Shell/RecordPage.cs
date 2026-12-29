using Janus.Base;
using Janus.Design;
using Janus.Runs;
using Janus.Session;
using Janus.Solos;
using Janus.State;
using Janus.Wire;

namespace Janus.Shell;

/// <summary>The page of what is open: a consolidation's own, a team's task, else the conversation alone. Only the record itself, once read, says which.</summary>
internal sealed partial class RecordPage : View
{
    private readonly AppStores stores;
    private readonly RecordModel run;
    private readonly SideWindows windows;
    private bool? consolidation;

    public RecordPage(AppStores stores, RecordModel run, SideWindows windows)
    {
        (this.stores, this.run, this.windows) = (stores, run, windows);
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var now = run.View.Consolidation is not null;
        if (consolidation == now) return;
        consolidation = now;
        var services = stores.Root.Services;
        Content = now ? new ConsolidationPage(stores, run, new Transcript(run, run.Lead, services.Effects, windows))
            : run.Owner == Owner.Run ? new RunPage(run, services, windows, Work) : new SessionPage(run, services, windows, new() { Work = Work });

        Around Work(RecordModel work) => work.Owner == Owner.Run ? RunPage.Panes(work, services, windows) : new();
    }
}
