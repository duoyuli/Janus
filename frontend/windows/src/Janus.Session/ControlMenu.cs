using Janus.Base;
using Janus.Design;
using Microsoft.UI.Xaml.Controls;
using Control = Janus.Wire.Control;

namespace Janus.Session;

/// <summary>One of the choices an agent offers for its session (the model, the effort, the mode), in its own terms, as a menu.</summary>
public static class ControlMenu
{
    public static DropDownButton Make(Control control, bool enabled, Action<string> pick)
    {
        var menu = Parts.Choice(control.Value, control.Label, control.Options.Select(o => Parts.Pick(o.Name, o.Value == control.Current, () => { if (o.Value != control.Current) pick(o.Value); })));
        menu.IsEnabled = enabled;
        ToolTipService.SetToolTip(menu, enabled ? control.Label : L.Text("会话正在打开，打开后可以切换"));
        return menu;
    }
}
