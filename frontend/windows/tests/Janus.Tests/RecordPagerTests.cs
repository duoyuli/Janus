using System.Net;
using System.Web;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class RecordPagerTests
{
    /// <summary>A list of records `9`…`0`, newest first, served as the server does.</summary>
    private sealed class Records
    {
        public List<string> All { get; } = [.. Enumerable.Range(0, 10).Reverse().Select(n => $"{n}")];
        public FakeService Service { get; } = new();
        public int Most { get; set; } = 500;

        public Records() => Service.Answers["/api/records"] = request =>
        {
            var query = HttpUtility.ParseQueryString(request.RequestUri!.Query);
            Assert.Equal("p1", query["project"]);
            var from = query["cursor"] is { } cursor ? All.IndexOf(cursor) + 1 : 0;
            var page = All.Skip(from).Take(Math.Min(Most, int.Parse(query["limit"]!, System.Globalization.CultureInfo.InvariantCulture))).ToList();
            var next = from + page.Count < All.Count ? $"\"{page[^1]}\"" : "null";
            return (HttpStatusCode.OK, $$"""{"records":[{{string.Join(',', page.Select(id => $$"""{"id":"{{id}}"}"""))}}],"next":{{next}}}""");
        };

        public RecordPager Pager(int size) => new(new Api(new("http://127.0.0.1:1"), () => "t", Service), "/api/records?project=p1", size);
    }

    private static string Shown(RecordPager p) => string.Concat(p.Records.Select(r => r.Id));

    [Fact]
    public void It_reads_on_to_the_last_page() => Run(async () =>
    {
        var pager = new Records().Pager(4);
        await pager.Refresh();
        Assert.Equal(("9876", "6"), (Shown(pager), pager.Next));
        await Task.WhenAll(pager.LoadMore(), pager.LoadMore());
        Assert.Equal("98765432", Shown(pager));
        await pager.LoadMore();
        await pager.LoadMore();
        Assert.Equal(("9876543210", null), (Shown(pager), pager.Next));
    });

    [Fact]
    public void Read_again_it_keeps_what_was_further_down() => Run(async () =>
    {
        var records = new Records();
        var pager = records.Pager(4);
        await pager.Refresh();
        await pager.LoadMore();
        records.Most = 4;
        records.All.Insert(0, "n");
        await pager.Refresh();
        Assert.Equal(("n98765432", "2"), (Shown(pager), pager.Next));
        records.All.Remove("8");
        records.Most = 500;
        await pager.Refresh();
        Assert.Equal(("n97654321", "1"), (Shown(pager), pager.Next));
    });

    [Fact]
    public void A_failed_read_keeps_the_list_and_retry_reads_what_failed() => Run(async () =>
    {
        var records = new Records();
        var pager = records.Pager(4);
        await pager.Refresh();
        records.Service.Gone = true;
        await pager.LoadMore();
        Assert.Equal(("9876", "读取任务记录失败"), (Shown(pager), pager.Problem?.Context));
        records.Service.Gone = false;
        await pager.Retry();
        Assert.Equal(("98765432", null), (Shown(pager), pager.Problem));
    });
}
