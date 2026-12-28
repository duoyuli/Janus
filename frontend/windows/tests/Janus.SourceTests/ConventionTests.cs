using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Janus.SourceTests;

public sealed partial class ConventionTests
{
    /// <summary>Without Windows 10 among the systems it says it supports, the text service of the Chinese input method gives the window no
    /// composition: pinyin arrives as letters.</summary>
    [Fact]
    public void The_manifest_says_windows_10_and_draws_at_each_screens_scale()
    {
        var manifest = XDocument.Load(Path.Combine(Sources.Windows, "src", "Janus", "app.manifest"));
        Assert.Contains("{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}", manifest.Descendants().Where(e => e.Name.LocalName == "supportedOS").Select(e => e.Attribute("Id")?.Value));
        Assert.Equal("PerMonitorV2", manifest.Descendants().Single(e => e.Name.LocalName == "dpiAwareness").Value);
        Assert.Contains("<ApplicationManifest>app.manifest</ApplicationManifest>", File.ReadAllText(Path.Combine(Sources.Windows, "src", "Janus", "Janus.csproj")), StringComparison.Ordinal);
    }

    /// <summary>Rows of a conversation differ in height by hundreds of times. `ItemsRepeater` guesses the height of those it has not made and
    /// jumps when it finds out; a conversation makes its latest stretch in full instead.</summary>
    [Fact]
    public void Nothing_is_listed_with_an_items_repeater() => Assert.Empty(Naming("ItemsRepeater"));

    /// <summary>A `ScrollViewer` that goes sideways keeps the wheel for itself: with the pointer on it the page stands still. What is wider than the page goes in
    /// `Sideways`.</summary>
    [Fact]
    public void No_scroll_viewer_goes_sideways() =>
        Assert.Empty(Naming("HorizontalScrollBarVisibility = ").Where(l => !l.Contains("HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled", StringComparison.Ordinal)).Concat(Naming("SetHorizontalScrollBarVisibility")));

    /// <summary>With `PreferredTheme`, Windows draws the title bar's buttons again on a thread of its own whenever its colors change, and ends the app one time in five (microsoft/WindowsAppSDK#7084). The scenario
    /// `contrast` changes them many times.</summary>
    [Fact]
    public void The_title_bar_is_not_left_to_follow_windows() => Assert.Empty(Naming("PreferredTheme"));

    /// <summary>The XAML compiler runs on Windows alone: a page in C# is checked wherever it is written.</summary>
    [Fact]
    public void Pages_are_written_in_csharp() => Assert.Equal(["src/Janus/App.xaml"], Sources.Files("src", ".xaml").Select(f => f.Name));

    /// <summary>WinRT takes a delegate on one of its own objects (`box.InvalidateMeasure`) for that object, and fails as it is handed over: on Windows alone, when it runs. A lambda
    /// is on the app's side.</summary>
    [Fact]
    public void No_method_of_another_object_is_handed_to_windows_as_it_is() =>
        Assert.Empty(from file in Sources.Files("src", ".cs")
                     from line in Sources.Code(file.Text)
                     where Handed().IsMatch(line.Text)
                     select $"{file.Name}:{line.Number} {line.Text.Trim()}");

    [GeneratedRegex(@"TryEnqueue\((?:[\w.]*Priority\.\w+, )?\w+\??(?:\.\w+)+\)|\.\w+ \+= \w+(?:\.\w+)+;")]
    private static partial Regex Handed();

    [Theory]
    [InlineData("input.DispatcherQueue.TryEnqueue(input.InvalidateMeasure);", true)]
    [InlineData("DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, input.InvalidateMeasure);", true)]
    [InlineData("input.Loaded += other.Shown;", true)]
    [InlineData("DispatcherQueue.TryEnqueue(() => input.InvalidateMeasure());", false)]
    [InlineData("DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, Draw);", false)]
    [InlineData("at += word.Text.Length;", false)]
    public void Only_a_method_of_another_object_counts(string line, bool counts) => Assert.Equal(counts, Handed().IsMatch(line));

    /// <summary>What a view shows it watches (`View.Watch`); a clock of its own would go on for one nobody sees, and a store hears the
    /// service's stream instead of asking again and again.</summary>
    [Fact]
    public void Nothing_asks_the_service_by_the_clock() => Assert.Empty(Naming("PeriodicTimer").Concat(Naming("System.Threading.Timer")).Concat(Naming("System.Timers")));

    /// <summary>What another program put on the clipboard or drags over the window throws when that program is busy or gone, and in a handler that ends the app. `Brought` and
    /// `ISystemEffects.Bring` ask for it, and what sets the clipboard is behind `ISystemEffects.Copy`.</summary>
    [Fact]
    public void What_other_programs_hand_over_is_asked_for_with_care()
    {
        Assert.DoesNotContain(Naming("DataView."), l => !l.StartsWith("src/Janus.Design/Brought.cs", StringComparison.Ordinal));
        Assert.All(Naming("Clipboard.SetContent"), l => Assert.Matches("^src/Janus\\.(Shell/WindowsEffects|Driver/)", l));
    }

    [Fact]
    public void No_file_is_past_two_thousand_lines() =>
        Assert.Empty(Sources.Files("src", ".cs").Concat(Sources.Files("tests", ".cs")).Where(f => f.Text.Count(c => c == '\n') > 2000).Select(f => f.Name));

    private static IEnumerable<string> Naming(string what) =>
        from file in Sources.Files("src", ".cs")
        from line in Sources.Code(file.Text)
        where line.Text.Contains(what, StringComparison.Ordinal)
        select $"{file.Name}:{line.Number} {line.Text.Trim()}";
}
