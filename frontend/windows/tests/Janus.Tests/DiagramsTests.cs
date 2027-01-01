using Janus.Platform;

namespace Janus.Tests;

public sealed class DiagramsTests
{
    /// <summary>A page that does what it is told: how wide the picture is, or a way to go wrong.</summary>
    private sealed class Told(Task held) : IDiagramPage
    {
        public int Drew { get; private set; }
        public bool Gone { get; private set; }
        public bool Closed { get; private set; }

        public async Task<DiagramPicture?> Draw(string source, bool dark)
        {
            Drew++;
            await Task.Yield();
            if (source == "held")
            {
                await held;
                return null;
            }
            if (source == "never") await Task.Delay(Timeout.Infinite);
            if (source == "ends") Gone = true;
            if (source is "ends" or "wrong") throw new InvalidOperationException(source);
            return source == "nothing" ? null : new([(byte)(dark ? 1 : 0)], int.Parse(source, System.Globalization.CultureInfo.InvariantCulture), 10);
        }

        public void Dispose() => Closed = true;
    }

    private readonly List<Told> opened = [];
    /// <summary>Until then the page is at the diagram "held".</summary>
    private readonly TaskCompletionSource goes = new();

    private static Task<DiagramPicture?> Draw(Diagrams diagrams, string source, bool dark) => diagrams.Draw(source, dark, TestContext.Current.CancellationToken);

    private Diagrams Made(TimeSpan? idle = null, Func<Task<string?>>? reads = null) =>
        new(html =>
        {
            Assert.Equal("page", html);
            opened.Add(new(goes.Task));
            return Task.FromResult<IDiagramPage?>(opened[^1]);
        })
        { Patience = TimeSpan.FromMilliseconds(300), Idle = idle ?? TimeSpan.FromMinutes(1), Reads = reads ?? (() => Task.FromResult<string?>("page")) };

    [Fact]
    public async Task What_is_drawn_is_kept_and_so_is_what_cannot_be()
    {
        var diagrams = Made();
        Assert.Null(diagrams.Drawn("20", false));
        var (light, dark) = (await Draw(diagrams, "20", false), await Draw(diagrams, "20", true));
        Assert.Equal(20, light!.Width);
        Assert.Equal([0, 1], light.Png.Concat(dark!.Png));
        Assert.Same(light, diagrams.Drawn("20", false));
        Assert.Same(light, await Draw(diagrams, "20", false));
        foreach (var bad in new[] { "nothing", "nothing", "nothing" }) Assert.Null(await Draw(diagrams, bad, false));
        Assert.Equal(3, opened.Single().Drew);
        foreach (var none in new[] { "", " \n", new string('1', Diagrams.Longest + 1) }) Assert.Null(await Draw(diagrams, none, false));
        Assert.Equal(3, opened.Single().Drew);
    }

    [Fact]
    public async Task One_that_takes_forever_or_ends_its_page_is_given_up_and_the_next_is_drawn()
    {
        var diagrams = Made();
        foreach (var (source, width) in new (string, double?)[] { ("20", 20), ("never", null), ("30", 30), ("ends", null), ("40", 40), ("never", null) })
            Assert.Equal(width, (await Draw(diagrams, source, false))?.Width);
        Assert.Equal([true, true, true], opened.Select(p => p.Closed));
    }

    /// <summary>The computer slept or the web view ended: that says nothing of the diagram. It is tried again when it is next looked at, and then no more.</summary>
    [Theory]
    [InlineData("never")]
    [InlineData("ends")]
    [InlineData("wrong")]
    public async Task What_went_wrong_once_is_tried_once_more(string source)
    {
        var diagrams = Made();
        for (var i = 0; i < 4; i++) Assert.Null(await Draw(diagrams, source, false));
        Assert.Equal(2, opened.Sum(p => p.Drew));
    }

    [Fact]
    public async Task The_page_is_asked_for_when_it_is_needed_and_let_go_of_when_not()
    {
        var asked = 0;
        var diagrams = Made(TimeSpan.FromMilliseconds(100), () => ++asked switch { 1 => Task.FromResult<string?>(null), 2 => throw new InvalidOperationException("no service"), _ => Task.FromResult<string?>("page") });
        Assert.Null(await Draw(diagrams, "20", false));
        Assert.Null(await Draw(diagrams, "20", false));
        Assert.NotNull(await Draw(diagrams, "20", false));
        Assert.NotNull(await Draw(diagrams, "30", false));
        Assert.Equal(3, asked);
        for (var i = 0; i < 200 && !opened[0].Closed; i++) await Task.Delay(20, TestContext.Current.CancellationToken);
        Assert.True(opened[0].Closed);
        Assert.NotNull(await Draw(diagrams, "30", false));
        Assert.Equal(3, asked);
        Assert.NotNull(await Draw(diagrams, "40", false));
        Assert.Equal(4, asked);
    }

    /// <summary>A computer without WebView2: every diagram stays as it is written.</summary>
    [Fact]
    public async Task Where_there_is_no_web_view_nothing_is_drawn_and_nothing_fails()
    {
        var diagrams = new Diagrams(_ => throw new FileNotFoundException()) { Reads = () => Task.FromResult<string?>("page") };
        Assert.Null(await Draw(diagrams, "20", false));
        Assert.Null(await Draw(new(_ => Task.FromResult<IDiagramPage?>(null)), "20", false));
    }

    [Fact]
    public async Task Those_no_longer_looked_at_leave_the_line()
    {
        var diagrams = Made();
        var gone = new CancellationTokenSource();
        var first = Draw(diagrams, "held", false);
        var all = Enumerable.Range(1, 20).Select(n => diagrams.Draw($"{n}", false, n % 2 == 0 ? gone.Token : default)).ToList();
        await gone.CancelAsync();
        goes.SetResult();
        await Task.WhenAll([first, .. all]);
        Assert.Equal(19, (await all[18])?.Width);
        Assert.Equal(11, opened.Single().Drew);
        Assert.Null(diagrams.Drawn("20", false));
    }
}
