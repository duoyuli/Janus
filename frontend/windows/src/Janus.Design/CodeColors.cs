using Janus.Base;
using Janus.Markdown;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>Code in its colors: the one place that colors it. What it is made of is read by <see cref="CodeText"/>.</summary>
public static class CodeColors
{
    /// <summary>Color <paramref name="runs"/> of what <paramref name="text"/> says, counted from <paramref name="at"/> in it.</summary>
    public static void Paint(TextBlock text, Many<CodeRun> runs, int at = 0)
    {
        foreach (var of in runs.GroupBy(r => r.Mark))
        {
            var colored = new TextHighlighter { Foreground = Brush(of.Key), Background = Theme.Clear };
            foreach (var run in of) colored.Ranges.Add(new(at + run.Start, run.Length));
            text.TextHighlighters.Add(colored);
        }
    }

    private static SolidColorBrush Brush(CodeMark mark) => mark switch
    {
        CodeMark.Keyword => Theme.CodeKeyword,
        CodeMark.String => Theme.CodeString,
        CodeMark.Constant => Theme.CodeConstant,
        CodeMark.Name => Theme.CodeName,
        CodeMark.Added => Theme.Add,
        CodeMark.Removed => Theme.Del,
        _ => Theme.CodeComment,
    };
}
