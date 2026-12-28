using Janus.Design;
using Janus.State;

namespace Janus.Driver;

/// <summary>`undrawable`: a part of the window that cannot be drawn while a word on something done shows, to see that the app goes on and says so.</summary>
internal sealed partial class Undrawable : View
{
    public Undrawable(AppStore root)
    {
        Watch(root, () => { if (root.Toast is not null) throw new InvalidOperationException("undrawable"); }, nameof(AppStore.Toast));
        Loaded += (_, _) => root.Show("undrawable");
    }
}
