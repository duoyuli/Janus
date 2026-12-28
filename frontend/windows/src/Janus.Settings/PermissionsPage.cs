using Janus.Base;
using Janus.Design;
using Janus.State;

namespace Janus.Settings;

/// <summary>Settings › 权限: what of the person's folder agents do not see. The Mac's page also has what macOS has to allow; Windows asks for none of that.</summary>
public sealed partial class PermissionsPage : View
{
    private readonly AppStores stores;
    private readonly HostEnvPart hostEnv;

    public PermissionsPage(AppStores stores)
    {
        this.stores = stores;
        hostEnv = new(stores);
        Content = Parts.Page(L.Text("权限"), hostEnv);
        Watch(stores.Root, Section, nameof(AppStore.SettingsSection));
    }

    private async void Section()
    {
        if (stores.Root.SettingsSection != SettingsSection.HostEnv || !IsLoaded) return;
        stores.Root.TakeSection();
        await stores.HostEnv.Load();
        UpdateLayout();
        hostEnv.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }
}
