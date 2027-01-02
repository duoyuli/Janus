using System.Globalization;
using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.Shell;
using Janus.State;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Driver;

/// <summary>
/// With `JANUS_SNAPSHOT_DIR` set, the app reads one command per line from `&lt;dir&gt;/cmd`, writes what it shows to `&lt;name&gt;.json` and pictures of its window to
/// `&lt;name&gt;.png`: the protocol of the Mac app's driver (`JanusDriver/Snapshots.swift`), so the same scripts drive both. A command means what it means there; one
/// this app does not have yet stops the batch, and `state` says which (`unknown`), and which keys or clicks did not get to the app (`missed`).
///
///     open start|start:loose|start:&lt;project&gt;|inbox|steward|project:&lt;id&gt;|loops:&lt;project&gt;|memory:&lt;project&gt;|run:&lt;id&gt;|solo:&lt;id&gt;|settings:&lt;tab&gt;|host-env|feedback
///     sidebar open|closed | sidebar group project|state | sidebar fold &lt;project&gt; | sidebar unfold &lt;chat&gt; (what it handed out) | back | forward | reload | click &lt;label&gt; | link &lt;words&gt; (that lead somewhere in a text) | answer yes|no|person (the app's own dialog asks, for keys to answer) | quit
///     appearance light|dark|system | size &lt;w&gt;x&lt;h&gt; | shot &lt;name&gt; | shot-frame &lt;name&gt; (with the title bar, as Windows draws it) | shot-screen &lt;name&gt; (what is
///     on the screen where it is, its menus too) | state &lt;name&gt; | stop-running
///     pick-folder &lt;path&gt; (what the folder picker answers, and where a file is saved) | pick-file &lt;path&gt; (several of either with `|` between) | fill &lt;field&gt; &lt;text&gt; (a field by its name)
///     clipboard busy|free (whether another program holds it as the app copies)
///     proposal &lt;chat&gt; &lt;n&gt; [employee] (what a click on the card in the chat does)
///     update-channel stable|rc | auto-update on|off | check-updates (「检查更新…」 in the menus) | update check|download|restart|retry (the update page's button)
///     front (the app's window, before the others) | notice &lt;title&gt; (a click on that notification)
///     close-window (its ×) | tray (a click on the icon by the clock) | tray &lt;line of its menu&gt; | shot-tray &lt;name&gt; (its menu open, on the whole screen) | end-session (the person signs out)
///     mouse &lt;button&gt; (the click of a real mouse) | mouse-down &lt;button&gt; | drag &lt;down by&gt; &lt;button&gt; (pressed and moved, still held) | mouse-up | key &lt;name&gt; [times] (`ctrl-shift-m`) | letters &lt;text&gt; (the keyboard, to what has the focus)
///     start-project &lt;id&gt;|loose | start-who &lt;who, as JSON&gt; | start-control &lt;id&gt; &lt;value&gt; | start-carry on|off | start-text &lt;text&gt; | start-go | new-project | close-sheet
///     page talk|plan|changes|files|audit|subtask:&lt;id&gt;|member:&lt;id&gt;|work:&lt;id&gt;|full (what shows beside the conversation)
///     draft member:lead|subtask:&lt;id&gt; &lt;text&gt; | focus member:lead|subtask:&lt;id&gt; (where to write in that conversation) | type &lt;text&gt; | press return|shift-return|command-return|command-backspace|escape|command-return-held|command-backspace-held [session] (real keys, in the composer) | paste &lt;path&gt; (the file, copied and pasted there) | point &lt;words&gt; (the pointer rests on them, in the conversation) | mouse-on &lt;words&gt; (a real click on those that begin so, in the conversation) | mouse-beside &lt;words&gt; (at the end of the line they are in) | wheel &lt;notches&gt; [code|beside] (a real wheel, up for more than none)
///     part requests run:&lt;id&gt;|solo:&lt;id&gt; &lt;session&gt; (what waits on the person in it, over the window's page) | part close | bring &lt;name&gt; (scroll a control into view) | dock-answer allow|deny
///     steward-tab today|followUps|briefs|wiki|sources|activity|(nothing: closed) | steward-full | steward-draft &lt;text&gt; | obsidian yes|no (whether the machine has it)
///     part changes run:&lt;id&gt;|solo:&lt;id&gt; &lt;session&gt; | row &lt;key&gt; (press a row of the diff) | shot-review &lt;name&gt; (the diff's own window)
///     undrawable (put a part in the window that fails as it is drawn again)
///     part delivery run:&lt;id&gt; &lt;session&gt; | doc &lt;path&gt; (a document of the record on screen, in its window) | doc-link &lt;target&gt; | doc-click &lt;label&gt; | shot-doc &lt;name&gt;
///     smooth &lt;name&gt; down [across]|idle|do &lt;command&gt; (what the frames of it cost, to &lt;name&gt;.json: `Smooth`; `across` is where in the window's width the list is, 0.5) | floor on|off (a list of empty rows over the page, the least a list costs)
///     legible &lt;field&gt; (fails when what is written in it is too close to its ground to read)
/// </summary>
// @project-doc docs/operations/20261227-windows.md#app
public sealed partial class Snapshots
{
    private readonly string dir;
    private readonly List<string> unknown = [];
    private readonly List<string> missed = [];
    private AppModel model = null!;
    private MainWindow window = null!;

    private Snapshots(string dir) => this.dir = dir;

    public DriverEffects Effects { get; } = new();
    public DriverUpdates Updates { get; } = new();
    public DriverStartup Startup { get; } = new();
    public DriverNotifications Notifications { get; } = new();

    /// <summary>The driver when a test drives the app; null otherwise.</summary>
    public static Snapshots? Of(IReadOnlyDictionary<string, string> env) => env.GetValueOrDefault("JANUS_SNAPSHOT_DIR") is { Length: > 0 } dir ? new(dir) : null;

    /// <summary>Reads `cmd` every tenth of a second and runs its lines, in order.</summary>
    public async void Start(AppModel driven, MainWindow shown)
    {
        (model, window) = (driven, shown);
        FollowNotices();
        var cmd = Path.Combine(dir, "cmd");
        while (true)
        {
            await Task.Delay(100);
            // A batch may be there before the app is, one the updater reopened; there is nothing to tell of until the page is on the screen, unless it stays put away.
            if (window is { Page.XamlRoot: null, AppWindow.IsVisible: true } || Take(cmd) is not { } lines) continue;
            for (var i = 0; i < lines.Length; i++)
            {
                try
                {
                    await Run(lines[i]);
                }
                catch (Missed e)
                {
                    // The test ends on it (`App.do`). Only the state is still written.
                    missed.Add($"{lines[i]}: {e.Message}");
                    i = Math.Max(i, lines.Length - 2);
                }
                catch (Exception e) when (e is not OutOfMemoryException)
                {
                    // Said in the state the batch ends with, where the test reads it.
                    unknown.Add($"{lines[i]}: {e}");
                    // The state itself could not be written: the test waits for its file.
                    if (lines[i].StartsWith("state ", StringComparison.Ordinal)) Write(lines[i]["state ".Length..], Json.Of(("unknown", Strings(unknown))));
                }
                if (i + 1 < lines.Length && !lines[i].StartsWith("state", StringComparison.Ordinal))
                    // A picture waits for the page to draw what the commands before it opened; anything else only lets the views update.
                    await Task.Delay(lines[i + 1].StartsWith("shot", StringComparison.Ordinal) ? 900 : 200);
            }
        }
    }

    /// <summary>The batch waiting in <paramref name="cmd"/>, taken; null while there is none. The test puts it there whole.</summary>
    private static string[]? Take(string cmd)
    {
        try
        {
            if (!File.Exists(cmd)) return null;
            using var file = new FileStream(cmd, FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete);
            if (file.Length == 0) return null;
            var text = new StreamReader(file).ReadToEnd();
            file.SetLength(0);
            return text.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        }
        catch (IOException)
        {
            return null;
        }
    }

    /// <summary>Do <paramref name="then"/> once the page shows what the models say: a view draws a moment after its model changed, in a turn of its own, and what a list shows is made as it is
    /// laid out. In that same turn, so nothing changes in between.</summary>
    private Task Drawn(Action then)
    {
        var done = new TaskCompletionSource();
        window.DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            try
            {
                window.Page.UpdateLayout();
                then();
                done.SetResult();
            }
            catch (Exception e) { done.SetException(e); }
        });
        return done.Task;
    }

    private async Task Run(string line)
    {
        var (name, arg) = Cut(line, ' ');
        switch (name)
        {
            case "state": await Drawn(() => Write(arg.Length > 0 ? arg : "state", State())); return;
            case "stop-running": await model.StopRunningAndStart(); return;
            case "shot": await Picture.Of(window.Page, Path.Combine(dir, arg + ".png")); return;
            case "shot-frame": await Picture.OfFrame(window, Path.Combine(dir, arg + ".png")); return;
            case "shot-screen": await Hand.Front(window); await Picture.OfScreen(window, Path.Combine(dir, arg + ".png")); return;
            case "size": Size(arg); return;
            case "appearance": Appearance.Choose(arg, window.Page, model.Services.Defaults); return;
            case "notice": Notifications.Click(arg); return;
            case "answer": (Effects.Answer, Effects.Dialogs) = (arg == "yes", arg == "person" ? new() { Window = window } : null); return;
            case "obsidian": Effects.Obsidian = arg == "yes"; return;
            case "clipboard": Effects.Busy = arg == "busy"; return;
            case "pick-folder": Effects.Folder = arg; return;
            case "pick-file": Effects.File = arg; return;
            case "fill": await Fill(arg); return;
            case "key": await Keys(arg); return;
            case "letters": await Letters(arg); return;
            case "letters-anywhere": await Hand.Type(window, arg); await Task.Delay(300); return;
            case "link": await Buttons.Follow(window, arg); return;
            case "legible": await Legible(arg); return;
            case "bring": Buttons.Bring(window, arg); return;
            case "click": await Buttons.Click(window, arg); return;
            case "mouse": await Buttons.ClickByMouse(window, arg); return;
            case "mouse-down": await Buttons.PressDown(window, arg); return;
            case "drag" when Cut(arg, ' ') is var (down, dragged): await Buttons.Drag(window, dragged, double.Parse(down, CultureInfo.InvariantCulture)); return;
            case "mouse-up": await Hand.Release(); return;
            case "quit": await window.Quit(); return;
            case "update-channel": model.Services.Updater.Following = arg == "rc" ? Channel.Rc : Channel.Stable; return;
            case "auto-update": model.Services.Updater.Automatic = arg == "on"; return;
        }
        if (await FromWindows(name, arg)) return;
        // Not connected yet: only what the start page has answers.
        if (model.Stores is not { } stores) return;
        var root = stores.Root;
        switch (name)
        {
            case "open": Open(root, arg); break;
            case "close-sheet": root.CloseSheet(); break;
            case "front": await Hand.Front(window); break;
            case "back": root.GoBack(); break;
            case "forward": root.GoForward(); break;
            case "check-updates": _ = root.CheckForUpdates(); break;
            case "update": _ = root.Update(Enum.Parse<UpdateAction>(arg, ignoreCase: true)); break;
            case "proposal" when arg.Split(' ') is [var chat, var n, .. var one]: await root.OpenProposal(chat, int.Parse(n, CultureInfo.InvariantCulture), one.FirstOrDefault()); break;
            case "reload": await root.ReadAll(); break;
            case "sidebar": Sidebar(stores.Sidebar, arg); break;
            case "part": Part(root, arg); break;
            case "smooth": await Measure(arg); break;
            case "floor": Floor(arg == "on"); break;
            case "undrawable": ((Grid)window.Page).Children.Add(new Undrawable(root)); break;
            case "row": await (bench ?? throw new InvalidOperationException("no part on screen")).Press(arg); break;
            case "shot-review": await Picture.Of((bench ?? throw new InvalidOperationException("no part on screen")).Window, Path.Combine(dir, arg + ".png")); break;
            case "doc": (bench ?? throw new InvalidOperationException("no part on screen")).Open(arg); break;
            case "doc-link": bench?.Follow(arg); break;
            case "doc-click": await (bench ?? throw new InvalidOperationException("no part on screen")).Click(arg); break;
            case "shot-doc": await (bench ?? throw new InvalidOperationException("no part on screen")).Shoot(Path.Combine(dir, arg + ".png")); break;
            case "dock-answer": bench?.AnswerDocked(arg == "deny"); break;
            default: if (!await Work(stores, name, arg) && !await Overview(stores, name, arg) && !await Agents(stores, name, arg)) unknown.Add(line); break;
        }
    }

    /// <summary>Writes into a field, once there is one of that name (up to two seconds).</summary>
    private async Task Fill(string arg)
    {
        // A field's name may have a space in it: the longest that fits.
        var into = await Buttons.Once(() => Buttons.Everything(window).OfType<Control>().Where(t => t is TextBox or PasswordBox && AutomationProperties.GetName(t) is { Length: > 0 } called && $"{arg} ".StartsWith(called + " ", StringComparison.Ordinal))
            .MaxBy(t => AutomationProperties.GetName(t).Length));
        var name = into is null ? Cut(arg, ' ').Item1 : AutomationProperties.GetName(into);
        // `\n` in it is a new line: a command is one.
        var text = arg[Math.Min(name.Length + 1, arg.Length)..].Replace("\\n", "\r", StringComparison.Ordinal);
        switch (into)
        {
            case TextBox field: field.Text = text; break;
            case PasswordBox field: field.Password = text; break;
            default: throw new InvalidOperationException($"no field 「{name}」 on screen");
        }
    }

    private async Task Legible(string name)
    {
        // A theme just chosen is drawn first.
        await Task.Delay(400);
        var contrast = await Picture.Contrast(Buttons.Everything(window).OfType<TextBox>().FirstOrDefault(t => AutomationProperties.GetName(t) == name) ?? throw new InvalidOperationException($"no field 「{name}」 on screen"));
        if (contrast < 120) throw new InvalidOperationException($"what is written in 「{name}」 is {contrast} from its ground");
    }

    private void Open(AppStore root, string where)
    {
        var (what, id) = Cut(where, ':');
        if (what == "settings" && id.Length == 0) root.OpenSettings();
        else if (what == "settings" && Enum.TryParse<SettingsTab>(id, ignoreCase: true, out var tab)) root.OpenSettings(tab);
        else if (what == "host-env") root.OpenSettings(SettingsSection.HostEnv);
        else if (what == "updates") root.OpenSettings(SettingsSection.Updates);
        else if (what == "feedback") root.OpenSettings(SettingsSection.Feedback);
        else if (To(what, id) is { } to) root.Open(to);
        else unknown.Add("open " + where);
    }

    private Bench? bench;

    /// <summary>A part of a conversation by itself, over the window's page.</summary>
    private void Part(AppStore root, string arg)
    {
        var page = (Grid)window.Page;
        if (bench is not null) page.Children.Remove(bench);
        bench = null;
        // What is under it is not on screen: a button there can have the same name.
        foreach (var under in page.Children.OfType<FrameworkElement>().Where(e => Grid.GetRow(e) == 1)) under.Visibility = arg == "close" ? Visibility.Visible : Visibility.Collapsed;
        if (arg == "close") return;
        var (what, of) = Cut(arg, ' ');
        var (record, session) = Cut(of, ' ');
        var (owner, id) = Cut(record, ':');
        if (what is not ("requests" or "changes" or "delivery")) throw new InvalidOperationException($"no part 「{what}」");
        bench = new(root, id, Owners.Of(owner), session, what);
        Grid.SetRow(bench, 1);
        page.Children.Add(bench);
    }

    private async Task Measure(string arg)
    {
        var (name, of) = Cut(arg, ' ');
        var (how, rest) = Cut(of, ' ');
        var smooth = new Smooth(window);
        Write(name, how switch
        {
            "down" => await smooth.Down(rest.Length > 0 ? double.Parse(rest, CultureInfo.InvariantCulture) : 0.5),
            "idle" => await smooth.Idle(),
            "do" => await smooth.Do(() => Run(rest)),
            _ => throw new InvalidOperationException($"no way to measure 「{how}」"),
        });
    }

    private ListView? floor;

    private void Floor(bool on)
    {
        var page = (Grid)window.Page;
        if (floor is not null) page.Children.Remove(floor);
        floor = null;
        if (!on) return;
        floor = new() { ItemsSource = Enumerable.Range(0, 4000).ToList(), SelectionMode = ListViewSelectionMode.None, Background = Theme.Pane, ItemContainerTransitions = [],
            ItemTemplate = (DataTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load("""<DataTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"><Border Height="20"/></DataTemplate>""") };
        Grid.SetRow(floor, 1);
        page.Children.Add(floor);
    }

    private static Screen? To(string what, string id) => what switch
    {
        "start" => new Screen.Start(id switch { "" => StartPlace.Anywhere, "loose" => StartPlace.InNone, _ => new(id) }),
        "inbox" => new Screen.Inbox(),
        "steward" => new Screen.Steward(),
        "project" => new Screen.Project(id),
        "loops" => new Screen.Loops(id),
        "memory" => new Screen.Memory(id),
        "run" => new Screen.Record(id, Owner.Run),
        "solo" => new Screen.Record(id, Owner.Solo),
        _ => null,
    };

    /// <summary>The page as `open` names it, the same on both systems.</summary>
    private static string? Name(Screen? screen) => screen switch
    {
        Screen.Start(var place) => place.Loose ? "start:loose" : place.ProjectId is { } id ? $"start:{id}" : "start",
        Screen.Inbox => "inbox",
        Screen.Steward => "steward",
        Screen.Project(var id) => $"project:{id}",
        Screen.Loops(var id) => $"loops:{id}",
        Screen.Memory(var id) => $"memory:{id}",
        Screen.Record(var id, var owner) => $"{(owner == Owner.Solo ? "solo" : "run")}:{id}",
        _ => null,
    };

    private static void Sidebar(SidebarModel side, string arg)
    {
        var (what, value) = Cut(arg, ' ');
        switch (what)
        {
            case "group": side.Grouping = value == "state" ? SidebarModel.By.State : SidebarModel.By.Project; break;
            case "fold": side.Fold(value); break;
            case "unfold": side.Unfold(value); break;
            default: side.Open = what != "closed"; break;
        }
    }

    /// <summary>In the page's pixels, as on the Mac.</summary>
    private void Size(string arg)
    {
        var (w, h) = Cut(arg, 'x');
        // Asked for as the app starts, the page may be in no window yet.
        var scale = window.Page.XamlRoot?.RasterizationScale ?? Dpi.Of(window.AppWindow);
        var asked = new Windows.Graphics.SizeInt32((int)(double.Parse(w, CultureInfo.InvariantCulture) * scale), (int)(double.Parse(h, CultureInfo.InvariantCulture) * scale));
        window.AppWindow.ResizeClient(asked);
        // Windows keeps a window no larger than the screen, which on the machine that runs the tests is small.
        if (window.AppWindow.ClientSize is var got && (got.Width < asked.Width || got.Height < asked.Height))
            Picture.Stretch(window, asked.Width - got.Width, asked.Height - got.Height);
    }

    private static (string, string) Cut(string s, char at) => s.IndexOf(at, StringComparison.Ordinal) is var i && i < 0 ? (s, "") : (s[..i], s[(i + 1)..]);

    /// <summary>Whole or not at all: the test reads it as soon as it is there.</summary>
    private void Write(string name, Json what)
    {
        var to = Path.Combine(dir, name + ".json");
        File.WriteAllBytes(to + ".new", what.Utf8(pretty: true));
        File.Move(to + ".new", to, overwrite: true);
    }
}
