using Janus.Design;
using Janus.Employees;
using Janus.Library;
using Janus.Overview;
using Janus.Projects;
using Janus.Review;
using Janus.Runs;
using Janus.Settings;
using Janus.Solos;
using Janus.State;
using Janus.Steward;
using Microsoft.UI.Xaml;

namespace Janus.Shell;

/// <summary>Which page shows for where the window is: the one place that knows them all. A feature's page is put here once it is made.</summary>
internal static class Pages
{
    public static UIElement? Of(AppStores stores, SideWindows windows) => stores.Root.Screen switch
    {
        Screen.Start(var place) when place == StartPlace.Anywhere => new AnywherePage(stores),
        Screen.Start(var place) => new StartPage(stores.Root, stores.Start, place),
        Screen.Inbox => new InboxPage(stores),
        Screen.Steward => new StewardPage(stores.Steward, page => new Documents(stores.Root, windows).Links(DocSource.Local, () => Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), page)),
        Screen.Project(var id) => new ProjectPage(stores, id),
        Screen.Loops(var id) => new LoopsPage(stores, id),
        Screen.Memory(var id) => new MemoryPage(stores, id),
        // The record store follows the page shown: the record is there before its page is.
        Screen.Record => stores.Records.Shown is { } record ? new RecordPage(stores, record, windows) : null,
        _ => null,
    };

    /// <summary>A page of the settings.</summary>
    public static UIElement? Settings(AppStores stores, SettingsTab tab) => tab switch
    {
        SettingsTab.General => new GeneralPage(stores),
        SettingsTab.Permissions => new PermissionsPage(stores),
        SettingsTab.About => new AboutPage(stores),
        SettingsTab.Agents => new AgentsPage(stores),
        SettingsTab.Employees => new PeoplePage(stores.Root, stores.Employees),
        SettingsTab.Steward => new StewardSettings(stores.Steward),
        SettingsTab.Library => new LibraryPage(stores.Root, stores.Library),
        SettingsTab.Usage => new UsagePage(stores),
        _ => null,
    };

    /// <summary>The editor for what is open over the window: each feature's sheets, by their records.</summary>
    public static SheetFrame Sheet(AppStores stores, Sheet sheet) => sheet switch
    {
        GuideSheet => new GuideForm(stores.Root),
        AgentSheet agent => new AgentEditor(stores, agent),
        LogSheet log => new LogView(stores.Root, log),
        WhatsNewSheet news => new WhatsNewView(stores.Root, news),
        EmployeeSheet(var edit) => new EmployeeEditor(stores.Root, stores.Employees, edit),
        GroupSheet(var name) => new GroupEditor(stores.Root, stores.Employees, name),
        PresetSheet preset => new PresetEditor(stores.Root, preset),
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
        ConnectSheet(var connect) => new ConnectForm(stores.Steward, connect),
        WikiSheet(var page) => new WikiEditor(stores.Steward, page),
        RoutineSheet(var edit) => new RoutineForm(stores.Steward, edit),
        FollowUpSheet(var send) => new FollowUpForm(stores.Steward, send),
        _ => throw new ArgumentOutOfRangeException(nameof(sheet), sheet.Id, "no editor for it"),
    };
}
