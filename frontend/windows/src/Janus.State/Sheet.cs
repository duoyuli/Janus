using Janus.Base;

namespace Janus.State;

/// <summary>The editor over the window: one at a time, each a record with what it opens on. A feature adds its own beside its store, and `Pages.Sheet` draws it.</summary>
/// <param name="Id">The same while it shows, whatever is changed in it: another id takes its place.</param>
public abstract record Sheet(string Id);

public sealed partial class AppStore
{
    /// <summary>What is open over the page, which waits until it is closed.</summary>
    public Sheet? Sheet { get; private set => Set(ref field, value); }

    public void Show(Sheet sheet)
    {
        if (Sheet is not null && Sheet.Id != sheet.Id) SheetLeft();
        Sheet = sheet;
    }

    public void CloseSheet()
    {
        if (Sheet is GuideSheet) Services.Defaults.Set(GuideKey, true);
        Sheet = null;
        SheetLeft();
    }

    public Task<bool> MayDiscard() => Services.Effects.Ask(new(L.Text("放弃未保存的更改？"), L.Text("关闭后，这次的修改不会保存。"), L.Text("放弃更改")));
}
