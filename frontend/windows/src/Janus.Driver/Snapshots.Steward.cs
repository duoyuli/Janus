using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Driver;

/// <summary>The commands and the state of the steward's page, as the Mac's driver has them (`Snapshots+Steward.swift`).</summary>
public sealed partial class Snapshots
{
    /// <summary>Whether <paramref name="name"/> is one of them; done if so.</summary>
    private static bool Steward(StewardStore steward, string name, string arg)
    {
        switch (name)
        {
            case "steward-tab": steward.Tab = arg.Length == 0 ? null : Enum.Parse<StewardTab>(arg, ignoreCase: true); break;
            case "steward-full": steward.Full = !steward.Full; break;
            case "steward-draft": steward.Draft = arg; break;
            default: return false;
        }
        return true;
    }

    /// <summary>What the page of the briefs shows: which of them by its name (null for how to ask for one more), and what another than the daily one wrote.</summary>
    private static Json Briefs(StewardStore steward) => Json.Of(("name", steward.BriefShown?.Name), ("drafts", steward.Drafts.Value?.Json ?? Json.Null));

    /// <summary>The sheet that connects an account, but for what is typed in it: a key may be.</summary>
    private static Json Connecting(StewardConnect? c) => c is null ? Json.Null : Json.Of(("preset", c.Preset.Id), ("step", c.At.ToString().ToLowerInvariant()), ("flow", c.Flow?.Json ?? Json.Null),
        ("preview", c.Preview?.Json ?? Json.Null), ("want", c.Want), ("tools", Strings(c.Tools.Order())), ("busy", c.Busy), ("ready", c.Ready));

    /// <summary>How the page lies: whether its panel goes over the conversation, and how much of the conversation is below what is seen, how far down that is, how many rows of it are made, and the tabs in sight.</summary>
    private Json StewardPage()
    {
        var talk = Buttons.Everything(window).OfType<ScrollViewer>().FirstOrDefault(v => AutomationProperties.GetName(v) == L.Text("对话"));
        return Json.Of(("over", Buttons.Everything(window).OfType<PanelBeside>().FirstOrDefault()?.Narrow is true),
            ("scrolls", talk is null ? Json.Null : talk.ScrollableHeight), ("below", talk is null ? Json.Null : talk.ScrollableHeight - talk.VerticalOffset), ("top", talk?.VerticalOffset),
            ("made", talk is null ? Json.Null : Buttons.Everything(talk).OfType<KeyedPanel>().First().Children.Count), ("tabs", Strings(Tabs())));
    }

    private IEnumerable<string> Tabs()
    {
        foreach (var view in Buttons.Everything(window).OfType<ScrollView>())
        {
            var tabs = Buttons.Everything(view).OfType<Button>().ToList();
            if (tabs.Any(b => AutomationProperties.GetName(b) == "Wiki")) return tabs.Where(b => b.TransformToVisual(view).TransformPoint(default).X is var x && x >= -1 && x + b.ActualWidth <= view.ActualWidth + 1).Select(AutomationProperties.GetName);
        }
        return [];
    }
}
