using Janus.Base;
using Janus.Design;
using Janus.Employees;
using Janus.Library;
using Janus.Overview;
using Janus.Projects;
using Janus.Runs;
using Janus.Settings;
using Janus.Solos;
using Janus.State;
using Microsoft.UI.Xaml;

namespace Janus.Shell;

/// <summary>Which page shows for where the window is: the one place that knows them all. A feature's page is put here once it is made.</summary>
internal static class Pages
{
    public static UIElement? Of(AppStores stores) => stores.Root.Screen switch
    {
        Screen.Start(var place) => new StartPage(stores.Root, stores.Start, place),
        Screen.Inbox => new InboxPage(stores),
        Screen.Steward => NotYet(L.Text("管家")),
        Screen.Project(var id) => new ProjectPage(stores, id),
        Screen.Loops(var id) => new LoopsPage(stores, id),
        Screen.Memory(var id) => new MemoryPage(stores, id),
        // The record store follows the page shown: the record is there before its page is.
        Screen.Record => stores.Records.Shown is { } record ? new RecordPage(stores, record) : null,
        _ => null,
    };

    /// <summary>A page of the settings.</summary>
    public static UIElement? Settings(AppStores stores, SettingsTab tab) => tab switch
    {
        SettingsTab.General => new GeneralPage(stores),
        SettingsTab.About => new AboutPage(stores),
        SettingsTab.Agents => new AgentsPage(stores),
        SettingsTab.Employees => new PeoplePage(stores.Root, stores.Employees),
        SettingsTab.Steward => NotYet(L.Text("管家")),
        SettingsTab.Library => new LibraryPage(stores.Root, stores.Library),
        SettingsTab.Usage => new UsagePage(stores),
        _ => null,
    };

    /// <summary>The editor for what is open over the window: each feature's sheets, by their records.</summary>
    public static SheetFrame Sheet(AppStores stores, Sheet sheet) => sheet switch
    {
        AgentSheet agent => new AgentEditor(stores, agent),
        LogSheet log => new LogView(stores.Root, log),
        EmployeeSheet(var edit) => new EmployeeEditor(stores.Root, stores.Employees, edit),
        GroupSheet(var name) => new GroupEditor(stores.Root, stores.Employees, name),
        PresetSheet preset => new PresetEditor(stores.Root, preset),
        CrewSheet crew => new CrewForm(crew),
        GoalSheet goal => new GoalForm(goal, stores.Root.Services),
        NewProjectSheet => new NewProjectForm(stores.Root),
        ProposalSheet(var draft) => new ProposalEditor(stores.Root, draft),
        SkillSheet(var draft) => new SkillEditor(stores.Root, stores.Library, draft),
        SkillTextSheet skill => new SkillReader(stores.Root, skill),
        McpSheet(var editing) => new McpEditor(stores.Root, stores.Library, editing),
        ProjectSheet(var project) => new ProjectSettings(stores.Root, project),
        LoopSheet to => new LoopEditor(stores, to),
        MemorySheet to => new MemoryEditor(stores, to),
        SharedContextSheet to => new SharedContextEditor(stores.Root, to),
        _ => throw new ArgumentOutOfRangeException(nameof(sheet), sheet.Id, "no editor for it"),
    };

    /// <summary>A page the Mac app has and this one does not have yet.</summary>
    private static UIElement NotYet(string title)
    {
        var said = Parts.Column(8, Parts.Heading(Parts.Text(title, Face.PaneTitle)), Parts.Text(L.Text("Windows 版还没有这一页。"), color: Theme.Dim, wrap: true));
        (said.HorizontalAlignment, said.VerticalAlignment) = (HorizontalAlignment.Center, VerticalAlignment.Center);
        return said;
    }
}
