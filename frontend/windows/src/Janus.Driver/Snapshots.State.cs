using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Driver;

/// <summary>`state <name>`: what the app shows, under the Mac driver's keys (`Snapshots+State.swift`). One this app has nothing for is not written.</summary>
public sealed partial class Snapshots
{
    private readonly List<string> toasts = [];

    /// <summary>What the app told the person, for longer than it shows.</summary>
    private void FollowNotices()
    {
        model.Changed += _ =>
        {
            if (model.Stores?.Root is not { } root) return;
            root.Changed += property =>
            {
                if (property == nameof(AppStore.Toast) && root.Toast is { } said) toasts.Add(said);
            };
        };
    }

    private Json State()
    {
        if (model.Stores is not { } stores || stores.Root.Setup is not { } setup)
            return Json.Of(("agents", Json.Null), ("backend", Phase(model.Backend.Now)), ("problem", model.Backend.Now is Backend.Phase.Failed(var why) ? why.Json : Json.Null), ("detail", Detail()),
                ("tray", TrayState()), ("opened", Strings(Effects.Opened.Select(u => u.AbsoluteUri))), ("revealed", Strings(Effects.Revealed)), ("unknown", Strings(unknown)), ("missed", Strings(missed)));
        var root = stores.Root;
        return Json.Of(
            ("backend", Phase(model.Backend.Now)), ("owned", model.Backend.Owned), ("connected", root.ServiceLostAt is null),
            ("screen", Name(root.Screen)), ("inFront", root.InFront), ("settings", root.ShowingSettings), ("settingsTab", root.SettingsTab.ToString().ToLowerInvariant()), ("sheet", root.Sheet?.Id), ("language", L.ServerLanguage),
            ("history", Json.Of(("back", Strings(root.BackStack.Select(s => Name(s)!))), ("forward", Strings(root.ForwardStack.Select(s => Name(s)!))), ("canGoBack", root.CanGoBack))),
            ("toast", toasts.LastOrDefault()), ("toasts", Strings(toasts)),
            ("asked", Effects.Asked is { } q ? Json.Of(("title", q.Title), ("text", q.Text), ("warnings", Strings(q.Warnings)), ("ok", q.Yes)) : Json.Null),
            ("problems", Json.List(root.Problems.Select(p => p.Problem.Json))),
            ("sheetProblems", Json.List(root.Sheet is { } sheet ? root.ProblemsIn(sheet.Id).Select(p => p.Problem.Json) : [])),
            // macOS asks for its permissions over the window; Windows has none.
            ("permissionsReview", false),
            ("opened", Strings(Effects.Opened.Select(u => u.AbsoluteUri))), ("revealed", Strings(Effects.Revealed)), ("openedFiles", Strings(Effects.Files)), ("copied", Effects.Copied), ("autoUpdate", model.Services.Updater.Automatic), ("updateChannel", model.Services.Updater.Following == Channel.Rc ? "rc" : "stable"), ("update", Update()),
            ("agents", Json.List(setup.Agents.Select(a => Json.Of(("id", a["id"]), ("phase", a["phase"]), ("pill", a["pill"]))))),
            ("employees", Json.List(setup.Employees.Select(e => Json.Of(("id", e.Id))))),
            ("projects", Json.List(setup.Projects.Select(p => Json.Of(("id", p.Id), ("name", p.Name), ("path", p.Path), ("who", p.Who?.Json ?? Json.Null), ("whoName", p.WhoName),
                ("problems", Strings(p.Problems.Select(x => x.Text))))))),
            ("presets", Json.List(setup.Presets.Select(p => Json.Of(("id", p.Id), ("name", p.Name), ("line", p.Line))))),
            ("employeeEdit", EmployeeEdit(stores)), ("focused", Focused()), ("typing", Typing()), ("fields", Written()),
            ("runtimes", Runtimes(stores.Agents)), ("logins", Logins(setup)), ("hostEnv", HostEnv(stores.HostEnv)), ("hostTry", stores.HostEnv.Tried ?? Json.Null),
            ("timeZone", stores.Preferences.TimeZone ?? Json.Null), ("appHours", Format.Zone.BaseUtcOffset.TotalHours), ("otherDevices", stores.Preferences.OtherDevices ?? Json.Null), ("sendKey", stores.Preferences.SendKey.ToString()),
            ("launchAtLogin", stores.Preferences.AtLogin?.ToString().ToLowerInvariant()), ("tray", TrayState()), ("notices", Json.List(Notifications.Standing.Select(n => Json.Of(("title", n.Title), ("text", n.Text))))), ("feedback", root.FeedbackText), ("usage", stores.Usage.Summary.Value?.Text),
            ("start", Start(stores.Start)), ("run", Run(stores.Records.Shown)),
            ("pending", Entries(root.Inbox.View.Pending)), ("later", Entries(root.Inbox.View.Later)), ("working", Strings(root.Sidebar.AtWork.Select(r => r.Id))),
            ("loops", Loops(stores)), ("loopsStopped", stores.Loops.Stopped?.Json ?? Json.Null), ("loopLog", stores.Loops.Log is { } log ? Json.Of(("loop", log.Loop), ("wakes", Json.List(log.Wakes.Select(w => w.Json)))) : Json.Null), ("memory", Memory(stores)), ("renaming", root.Renaming?.Id),
            ("steward", stores.Steward.View?.Json ?? Json.Null), ("stewardTab", stores.Steward.Tab is { } tab ? System.Text.Json.JsonNamingPolicy.CamelCase.ConvertName($"{tab}") : Json.Null), ("stewardPanelFull", stores.Steward.Full),
            ("stewardPicked", stores.Steward.Picking is null ? Json.Null : Strings(stores.Steward.Picked.Select(f => f.Id))),
            ("stewardBrief", Briefs(stores.Steward)), ("stewardDraft", stores.Steward.Draft), ("stewardImages", Json.List(stores.Steward.Images.Select(i => Json.Of(("name", i.Name))))), ("stewardWorking", stores.Steward.View?.Working?.Line(Format.NowMs())),
            ("stewardTest", stores.Steward.Tried is { } tried ? Json.Of(("ok", tried.Ok), ("text", tried.Text)) : Json.Null), ("stewardWikiPage", stores.Steward.Wiki.Page?.Json ?? Json.Null), ("stewardWikiRemote", stores.Steward.Wiki.Address is { } at ? Json.Of(("url", at.Url), ("testing", at.Testing), ("checks", Json.List(at.Checks.Select(k => Json.Of(("line", k.Line), ("detail", k.Detail), ("tone", $"{k.Tone}")))))) : Json.Null), ("stewardPage", StewardPage()), ("stewardConnect", Connecting(stores.Steward.Connecting)),
            ("inboxWaiting", root.Pending), ("windows", Strings(window.Windows?.Shown ?? [])), ("read", Strings((window.Windows?.Shown ?? []).SelectMany(w => Buttons.Texts(window.Windows!.Page(w)!)))), ("place", Place()), ("room", Room()), ("colors", Colors()), ("lineHeight", Buttons.Everything(window).OfType<TextBlock>().Where(t => t.FontSize == Face.Text.Size && t.FontFamily.Source == Face.Sans.Source && t.ActualHeight > 0).Select(t => t.ActualHeight).DefaultIfEmpty().Min()), ("kept", root.Services.Defaults["janus.window"]), ("part", bench?.State ?? Json.Null), ("sidebar", Sidebar(stores)), ("clickable", Strings(Buttons.Labels(window))), ("texts", Strings(Buttons.Texts(window))), ("beyond", Strings(Buttons.Beyond(window))), ("whole", Strings(Buttons.Whole(window.Page))), ("asking", Json.List(Buttons.Asking(window.Page))), ("on", Strings(Buttons.On(window))), ("unknown", Strings(unknown)), ("missed", Strings(missed)));
    }

    /// <summary>What the update page says and is set to, whether it is open or not.</summary>
    private Json Update()
    {
        var (updater, said) = (model.Services.Updater, model.Services.Updater.Status);
        return Json.Of(("enabled", updater.Enabled), ("current", updater.Current), ("title", said.Title), ("note", said.Note), ("progress", said.Progress is { } done ? done : Json.Null), ("busy", said.Busy), ("action", said.Action is { } action ? UpdateStatus.Label(action) : null),
            ("problem", said.Problem?.Json ?? Json.Null), ("channelNote", updater.ChannelNote),
            ("latest", updater.Latest?.Version), ("installed", Updates.Installed));
    }

    /// <summary>How the box with the end of the log stands: how far it goes and how much of it is below what is seen.</summary>
    private Json Detail() => Buttons.Everything(window).OfType<ScrollViewer>().FirstOrDefault(v => AutomationProperties.GetName(v) == L.Text("详细信息")) is { } box
        ? Json.Of(("scrolls", box.ScrollableHeight), ("below", box.ScrollableHeight - box.VerticalOffset)) : Json.Null;

    private static Json Sidebar(AppStores stores)
    {
        var (side, view) = (stores.Sidebar, stores.Root.Sidebar);
        return Json.Of(("open", side.Open), ("dragging", stores.Mover.Drag?.Id), ("lands", stores.Mover.Drag?.Lands ?? -1), ("undo", stores.Root.Undoing.Last?.Name), ("redo", stores.Root.Undoing.Next?.Name), ("grouping", side.Grouping == SidebarModel.By.State ? "state" : "project"), ("folded", Strings(side.Folded)), ("unfolded", Strings(side.Unfolded)),
            ("projects", Json.List(view.Projects.Select(Group))), ("byState", Json.List(view.ByState.Select(Group))), ("loose", Json.List(view.Loose.Select(Row))), ("looseMore", view.LooseMore),
            // All that a chat handed out, where the person asked for it.
            ("whole", Json.Of([.. side.Unfolded.Where(id => side.Whole(id) is { Loaded: true }).Select(id => (id, Json.List(side.Whole(id)!.Records.Select(Row))))])),
            ("cloning", Json.List(view.Cloning.Select(c => Json.Of(("id", c.Id), ("name", c.Name), ("failed", c.Failed), ("line", c.Line), ("why", c.Why))))));
    }

    private static Json Group(SidebarView.Group g) => Json.Of(("id", g.Id), ("name", g.Name), ("waiting", g.Waiting), ("working", g.Working), ("more", g.More),
        ("records", Json.List(g.Records.Select(Row))), ("loops", g.Loops is { } l ? Json.Of(("count", l.Count), ("waiting", l.Waiting), ("line", l.Line)) : Json.Null));

    private static Json Row(RecordRow r) => Json.Of(("id", r.Id), ("owner", r.Owner == Owner.Solo ? "solo" : "run"), ("title", r.Title), ("label", r.Label.Text), ("waiting", r.Waiting),
        ("time", r.Time), ("atWork", r.AtWork), ("people", Strings(r.People.Select(p => p.Name))),
        ("under", r.Under is { } under ? Json.Of(("waiting", under.Waiting), ("more", under.More), ("records", Json.List(under.Records.Select(Row)))) : Json.Null));

    /// <summary>What the page is painted with now.</summary>
    private static Json Colors() => Json.Of(("ground", $"{Theme.Ground.Color}"), ("ink", $"{Theme.Ink.Color}"), ("picked", $"{Theme.Picked.Color}"), ("accent", $"{Theme.Accent.Color}"));

    /// <summary>What is free of the screen the window is on, in its own pixels.</summary>
    private Json Room()
    {
        var free = Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(window.AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.Nearest).WorkArea;
        return Json.Of(("width", free.Width), ("height", free.Height));
    }

    /// <summary>Where the window is and how large, in the screen's pixels.</summary>
    private Json Place()
    {
        var at = window.AppWindow;
        return Json.Of(("x", at.Position.X), ("y", at.Position.Y), ("width", at.Size.Width), ("height", at.Size.Height), ("scale", Dpi.Of(at)),
            ("filled", at.Presenter is Microsoft.UI.Windowing.OverlappedPresenter { State: Microsoft.UI.Windowing.OverlappedPresenterState.Maximized }));
    }

    private static Json Strings(IEnumerable<string> all) => Json.List(all.Select(s => (Json)s));

    private static string Phase(Backend.Phase phase) => phase switch
    {
        Backend.Phase.Starting => "starting",
        Backend.Phase.Ready => "ready",
        Backend.Phase.Failed => "failed",
        Backend.Phase.Stale => "stale",
        _ => "held",
    };
}
