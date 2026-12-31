using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Steward;

/// <summary>The steward's page: the conversation with it, and beside it a panel with what came of that and what it did. Until it has a model and the person's consent, where it is set up is there instead.
/// Everything shown is the server's view (`GET /api/steward`).</summary>
public sealed partial class StewardPage : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel bar = new() { Padding = new(24, 9, 16, 9), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
    private readonly Border middle = new();
    private readonly Beside beside;
    private PanelBeside? desk;
    private StewardStart? start;
    private StewardPanel? panel;
    /// <summary>What was put into the box and looked for so far, as the page last made room for it.</summary>
    private (int Written, int Seeks) made;

    /// <param name="links">Where the links in what it writes lead, clicked on this page.</param>
    public StewardPage(StewardStore store, Func<FrameworkElement, Beside> links)
    {
        (this.store, made, beside) = (store, (store.Written, store.Seeks), links(this));
        Grid.SetRow(middle, 1);
        Content = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { bar, middle } };
        // Wherever the keyboard is: what had it may have gone out of sight under the panel.
        var leave = new KeyboardAccelerator { Key = VirtualKey.Escape };
        leave.Invoked += (_, e) => e.Handled = StepBack();
        KeyboardAccelerators.Add(leave);
        Key(VirtualKey.A, () =>
        {
            if (store.Picking is null) return false;
            store.PickAll();
            return true;
        });
        Key(VirtualKey.Z, store.UndoLastSettled);
        KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Tab), nameof(StewardStore.Full), nameof(StewardStore.Written), nameof(StewardStore.Seeks));
        Watch(store.Root, Taken, nameof(AppStore.StewardAt));
        Unloaded += (_, _) => { if (!IsLoaded) store.LeaveFollowUps(); };
        _ = store.Load();
    }

    /// <summary>Ctrl and <paramref name="key"/> do <paramref name="act"/>, which says whether they did anything. In a field they are the field's. Anywhere else they do, as Esc does: the button that
    /// deleted, or took back, is gone, and Windows may have given the keyboard to one outside the page.</summary>
    private void Key(VirtualKey key, Func<bool> act)
    {
        var press = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
        press.Invoked += (_, e) => e.Handled = store.Root.Sheet is null && FocusManager.GetFocusedElement(XamlRoot) is not (TextBox or PasswordBox or RichEditBox) && act();
        KeyboardAccelerators.Add(press);
    }

    /// <summary>The person was taken to a tab from elsewhere in the app.</summary>
    private void Taken()
    {
        if (store.Root.StewardAt is not { } tab) return;
        (store.Tab, store.Root.StewardAt) = (tab, null);
    }

    private void Draw()
    {
        // What is put into the box, or looked for in the conversation, is to be seen there: a panel over it steps aside.
        if (made != (store.Written, store.Seeks))
        {
            made = (store.Written, store.Seeks);
            store.Full = false;
            if (desk is { Narrow: true }) store.Tab = null;
        }
        var ready = store.View is { Setup.Holds: false };
        bar.Show([new("bar", (store.Name, ready, store.Tab, store.View?.Wechat.State, store.View?.Wechat.Title), () => Bar(ready))]);
        if (store.View is not { } view)
        {
            var said = new Border { Child = Parts.Loaded(store.Read, store.Root, store.Load, _ => new Border()), MaxWidth = 480, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
            (desk, start, panel) = (null, null, null);
            Parts.Put(middle, said);
        }
        else if (!ready)
        {
            (desk, panel) = (null, null);
            Parts.Put(middle, start ??= new(store));
        }
        else
        {
            start = null;
            Parts.Put(middle, desk ??= Desk());
            panel = store.Tab is null ? null : panel ?? new(store, beside, wide => desk.Fits = wide);
            desk.Show(panel, store.Full);
        }
    }

    private PanelBeside Desk()
    {
        var made = new PanelBeside(new StewardTalk(store, beside));
        made.Loaded += (_, _) => store.Place(made.Narrow);
        made.SizeChanged += (_, _) => store.Over = made.Narrow;
        return made;
    }

    private Grid Bar(bool ready)
    {
        var name = Parts.Heading(Parts.Text(store.Name, Face.Strong));
        if (!ready) return Sized(Parts.Row(10, 1, StewardParts.Face(), name));
        var open = store.Tab is not null;
        var side = Parts.Symbol(Icon.Panel, open ? L.Text("关上右边一栏") : L.Text("打开今天、跟进、简报和 Wiki"), () => store.Tab = open ? null : StewardTab.Today, open ? Theme.Ink : Theme.Dim);
        AutomationProperties.SetItemStatus(side, open ? L.Text("已展开") : L.Text("已收起"));
        var wechat = store.View!.Wechat;
        var says = wechat.Linked ? L.Text($"微信 · {wechat.Title}") : L.Text("连接微信");
        var phone = Parts.Bare(Parts.Text(says, Face.Note, wechat.State == WechatState.Lapsed ? Theme.You : Theme.Dim), says, store.OpenWechat);
        phone.Padding = new(8, 4, 8, 5);
        return Sized(Parts.Row(10, 1, StewardParts.Face(), name, phone, side, Parts.Symbol(Icon.Settings, L.Text("管家的设置"), () => store.Root.OpenSettings(SettingsTab.Steward))));
    }

    private static Grid Sized(Grid row)
    {
        row.MinHeight = 32;
        return row;
    }

    /// <summary>Esc: picking follow-ups ends first; then a panel with the whole page goes back beside the conversation, one over the conversation closes.</summary>
    private bool StepBack()
    {
        if (store.Tab is null || desk is null) return false;
        if (store.Picking is not null) store.StopPicking();
        else if (store.Full) store.Full = false;
        else if (desk.Narrow) store.Tab = null;
        else return false;
        return true;
    }
}
