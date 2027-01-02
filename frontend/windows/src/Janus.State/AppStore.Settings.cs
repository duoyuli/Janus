using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The pages of the settings, in their order: the app's; who does the work; what they share.</summary>
public enum SettingsTab { General, Permissions, Agents, Employees, Steward, Library, Usage }

/// <summary>A part of a page of the settings that other places open.</summary>
public enum SettingsSection
{
    /// <summary>通用, at its top: the version and its updates.</summary>
    Updates,
    /// <summary>通用 › 反馈问题.</summary>
    Feedback,
    /// <summary>权限 › 不带给 Agent 的路径: what of the person's folder agents do not see.</summary>
    HostEnv,
    /// <summary>管家 › 隐私: whether chats and tasks are told about the person.</summary>
    StewardPrivacy,
}

public sealed partial class AppStore
{
    private const string TabKey = "janus.settingsTab";

    /// <summary>The settings fill the window; 返回 shows the page they were opened from again.</summary>
    public bool ShowingSettings
    {
        get;
        private set
        {
            // They cover all there was to take something back in.
            if (Set(ref field, value) && value) Undoing.Clear();
        }
    }

    /// <summary>The page of the settings. The last one opened comes back, or 通用 in place of one there no longer is.</summary>
    public SettingsTab SettingsTab { get; private set => Set(ref field, value); } = ((Json)services.Defaults.String(TabKey)).Named(SettingsTab.General);

    /// <summary>The part to bring on screen once its page shows; the page takes it (`TakeSection`).</summary>
    public SettingsSection? SettingsSection { get; private set => Set(ref field, value); }

    /// <summary>The Agents that cannot work until the person does something, as the server says of each.</summary>
    public int AgentsWaiting => Known.Agents.Count(a => !a["unavailable"].IsNull);

    /// <summary>At the page last looked at.</summary>
    public void OpenSettings() => ShowingSettings = true;

    public void OpenSettings(SettingsTab tab)
    {
        SettingsTab = tab;
        Services.Defaults.Set(TabKey, tab.ToString().ToLowerInvariant());
        ShowingSettings = true;
    }

    public void OpenSettings(SettingsSection section)
    {
        SettingsSection = section;
        OpenSettings(section switch
        {
            State.SettingsSection.Updates or State.SettingsSection.Feedback => SettingsTab.General,
            State.SettingsSection.HostEnv => SettingsTab.Permissions,
            _ => SettingsTab.Steward,
        });
    }

    /// <summary>Opens the page of the settings where <paramref name="fix"/> is put right; null when it names none this app has.</summary>
    public Action? WayTo(Fix fix) => !Enum.TryParse<SettingsTab>(fix.Tab, ignoreCase: true, out var tab) ? null : () =>
    {
        // That page has the presets beside the digital employees, and what is wrong is with who is in them.
        if (tab == SettingsTab.Employees) SettingsPeople = PeoplePane.Employees;
        OpenSettings(tab);
    };

    /// <summary>The part asked for, if any, once: the person scrolls freely after.</summary>
    public SettingsSection? TakeSection()
    {
        var asked = SettingsSection;
        SettingsSection = null;
        return asked;
    }
}
