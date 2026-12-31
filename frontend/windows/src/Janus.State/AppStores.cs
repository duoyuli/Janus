using Janus.Wire;

namespace Janus.State;

/// <summary>The stores of one server: the shared root every page reads, and each feature's, registered with the root's stream. A page takes the ones it uses.
/// A new feature adds its store here.</summary>
public sealed class AppStores
{
    public AppStores(Api api, AppServices services, string? serverNotice)
    {
        Root = new(api, services) { ServerNotice = serverNotice };
        Sidebar = new(services.Defaults, api);
        Mover = new(Root, Sidebar);
        Employees = new(Root);
        Records = new(Root);
        Start = new(Root, Records);
        Steward = new(Root);
        Root.StartsWork = Start;
        Library = new(Root);
        Loops = new(Root);
        Memory = new(Root);
        Agents = new(Root);
        HostEnv = new(Root);
        Usage = new(Root);
        Preferences = new(Root);
        Root.Listen(Employees, Records, Library, Loops, Memory, Agents, Preferences, Steward, Steward.Wiki, Sidebar);
    }

    public AppStore Root { get; }
    public SidebarModel Sidebar { get; }
    public ProjectMover Mover { get; }
    public EmployeesStore Employees { get; }
    public RecordStore Records { get; }
    public StartStore Start { get; }
    public LibraryStore Library { get; }
    public LoopsStore Loops { get; }
    public MemoryStore Memory { get; }
    public AgentsStore Agents { get; }
    public HostEnvStore HostEnv { get; }
    public UsageStore Usage { get; }
    public PreferencesStore Preferences { get; }
    public StewardStore Steward { get; }

    public void Close()
    {
        Root.Close();
        Records.Close();
    }
}
