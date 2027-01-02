using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>快捷键: the one that can be chosen, and under 「全部快捷键」 every one the app has (<see cref="KeyList"/>), to look up.</summary>
internal sealed partial class KeysPart : View
{
    public KeysPart(PreferencesStore store)
    {
        var send = new KeyedPanel();
        var list = new Border();
        var arrow = Parts.Symbol(Icon.ChevronRight, 12, Theme.Faint);
        Border all = null!;
        all = Parts.Way(L.Text("全部快捷键"), L.Text("应用里已有的，点开查看"), () => Unfold(list.Child is null), arrow);
        Unfold(false);
        Content = Parts.Block(L.Text("快捷键"), Parts.Column(0, send, all, list));
        Watch(store, () => send.Show([new("send", store.SendKey, () => Parts.Setting(L.Text("发送消息"),
            store.SendKey == SendKey.Enter ? L.Text("现在 Shift+Enter 换行，Ctrl+Enter 也能发送。") : L.Text("现在 Enter 换行。"),
            new Segmented<SendKey>(L.Text("发送消息"), [(SendKey.Enter, L.Text("Enter 发送")), (SendKey.ControlEnter, L.Text("Ctrl+Enter 发送"))], store.SendKey, key => store.SendKey = key)))]),
            nameof(PreferencesStore.SendKey));

        void Unfold(bool open)
        {
            list.Child = open ? Listed() : null;
            arrow.Glyph = ((char)(open ? Icon.ChevronDown : Icon.ChevronRight)).ToString();
            all.BorderThickness = new(0, 0, 0, open ? 1 : 0);
            AutomationProperties.SetItemStatus(all.Child, open ? L.Text("已展开") : L.Text("已收起"));
        }
    }

    private static StackPanel Listed()
    {
        var all = Parts.Column(0);
        all.Margin = new(16, 0, 0, 0);
        foreach (var part in Enum.GetValues<KeyList.Part>())
        {
            var title = Parts.Heading(Parts.Text(KeyList.Title(part), Face.NoteStrong, Theme.Faint));
            title.Margin = new(0, 14, 0, 2);
            all.Children.Add(title);
            var lines = KeyList.Lines(part);
            foreach (var line in lines)
            {
                var words = Parts.Column(1, Parts.Text(line.Title, wrap: true), line.When.Length == 0 ? null : Parts.Text(line.When, Face.Note, Theme.Faint, wrap: true));
                words.VerticalAlignment = VerticalAlignment.Center;
                var row = Parts.Lined(Parts.Row(20, 0, words, Keys(line.Keys)), last: ReferenceEquals(line, lines[^1]));
                row.Padding = new(0, 7, 0, 7);
                all.Children.Add(row);
            }
        }
        return all;
    }

    /// <summary>Each key as it is on the keyboard; those that do a part of it each, further apart.</summary>
    private static StackPanel Keys(IEnumerable<string> ways)
    {
        var all = Parts.Line(14);
        // As tall as a key, beside words of two lines too.
        all.VerticalAlignment = VerticalAlignment.Center;
        foreach (var way in ways)
        {
            var keys = Parts.Line(4);
            foreach (var key in way.Split('+'))
            {
                var name = Parts.Text(key, Face.Note, Theme.Dim);
                name.HorizontalAlignment = HorizontalAlignment.Center;
                keys.Children.Add(new Border { Child = name, MinWidth = 26, MinHeight = 24, Padding = new(6, 1, 6, 2), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Control });
            }
            all.Children.Add(keys);
        }
        return all;
    }
}
