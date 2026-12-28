using Janus.Design;
using Janus.Session;
using Janus.Solos;
using Janus.State;
using Janus.Wire;

namespace Janus.Shell;

/// <summary>The page of what is open: a consolidation's own, else the conversation. Only the record itself, once read, says which.</summary>
internal sealed partial class RecordPage : View
{
    private readonly AppStores stores;
    private readonly RecordModel run;
    private bool? consolidation;

    public RecordPage(AppStores stores, RecordModel run)
    {
        (this.stores, this.run) = (stores, run);
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var now = run.View.Consolidation is not null;
        if (consolidation == now) return;
        consolidation = now;
        var services = stores.Root.Services;
        Content = now ? new ConsolidationPage(stores, run, new Transcript(run, run.Lead, services.Effects)) : new SessionPage(run, services);
    }
}
