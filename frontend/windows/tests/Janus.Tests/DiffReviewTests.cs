using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Reviewing a diff: what is read when, the rows it is drawn from, and what is written on it.</summary>
public sealed class DiffReviewTests
{
    private const string Diff = "/api/runs/r/diff";
    private const string Hunks = """[{"id":0,"header":"@@ -1 +1,2 @@","lines":[{"id":1,"kind":"removed","text":"a","old":1},{"id":2,"kind":"added","text":"b","new":1}]}]""";

    private static string File(int id, string path, string hunks) => $$"""{"id":{{id}},"path":"{{path}}","hunks":{{hunks}},"added":1,"removed":1,"lines":2,"cut":0,"untracked":false}""";

    private static Json View(string diffs, bool heard = true) => Json.Parse("""
        {"page":{"inspector":{"diffs":[DIFFS]}},"subtasks":[{"id":"T1","member":"m1","title":"写"}],"sessions":{"member:lead":{"mode":{"enabled":HEARD}}}}
        """.Replace("DIFFS", diffs, StringComparison.Ordinal).Replace("HEARD", heard ? "true" : "false", StringComparison.Ordinal));

    private static string Of(string path, string kind = "subtask_changes", int seq = 1) => $$"""{"name":"n","path":"{{path}}","kind":"{{kind}}","subtask":"{{(kind == "run_changes" ? "" : "T1")}}","seq":{{seq}},"hash":"h{{seq}}"}""";

    private static (FakeService, FakeRecord, Reviews) Opened(string diffs, bool heard = true)
    {
        var service = new FakeService();
        service.Answers[Diff] = ask =>
        {
            var query = Uri.UnescapeDataString(ask.RequestUri!.Query);
            return (HttpStatusCode.OK, query.Contains("file=8", StringComparison.Ordinal) ? "{\"file\":" + File(8, "src/b.cs", Hunks.Replace("\"id\":1", "\"id\":11", StringComparison.Ordinal).Replace("\"id\":2", "\"id\":12", StringComparison.Ordinal)) + "}"
                : query.Contains("q=none", StringComparison.Ordinal) ? """{"files":[],"total":900,"matched":0}"""
                : $$"""{"files":[{{File(1, "a.cs", Hunks)}},{{File(8, "src/b.cs", "null")}}],"total":900,"matched":900}""");
        };
        service.Says($"{Diff}/message", """{"text":"审阅意见"}""");
        var record = new FakeRecord(service);
        var reviews = new Reviews(record) { Pause = TimeSpan.FromMilliseconds(5) };
        reviews.Show(new(View(diffs, heard)));
        return (service, record, reviews);
    }

    private static string Keys(DiffReview review) => string.Join(", ", review.Rows.Select(r => r.Key));

    [Fact]
    public void The_first_file_starts_open_and_another_is_read_when_it_is_opened() => Run(async () =>
    {
        var (service, _, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await Task.WhenAll(review.Begin(), review.Begin());
        Assert.Equal("file 1, hunk 0, line 1, line 2, file 8", Keys(review));
        Assert.Equal("900 个文件，列出前 2 个", review.List!.Heading(false));
        var turning = review.Turn(8);
        Assert.EndsWith("file 8, reading 8", Keys(review), StringComparison.Ordinal);
        await turning;
        Assert.EndsWith("file 8, hunk 0, line 11, line 12", Keys(review), StringComparison.Ordinal);
        await review.Turn(8);
        await review.Turn(8);
        Assert.Equal(2, service.Count($"GET {Diff}"));
    });

    /// <summary>What its agent changed comes first and starts open, wherever the server lists it.</summary>
    [Fact]
    public void A_chats_changes_come_in_two_parts() => Run(async () =>
    {
        var service = new FakeService();
        var brought = File(1, "a.cs", Hunks).Replace("\"untracked\":false", "\"untracked\":false,\"carried\":true", StringComparison.Ordinal);
        var total = 2;
        service.Answers[Diff] = ask => (HttpStatusCode.OK, ask.RequestUri!.Query.Contains("file=8", StringComparison.Ordinal) ? "{\"file\":" + File(8, "src/b.cs", Hunks) + "}"
            : $$"""{"files":[{{brought}},{{File(8, "src/b.cs", "null")}}],"total":{{total}},"matched":{{total}}}""");
        service.Says($"{Diff}/message", """{"text":"审阅意见"}""");
        var record = new FakeRecord(service);
        var reviews = new Reviews(record) { Pause = TimeSpan.FromMilliseconds(5) };
        reviews.Show(new(Json.Parse(View(Of("d", "run_changes")).ToString().Replace("{\"page\"", "{\"title\":\"加合计\",\"run\":{\"kind\":\"chat\"},\"page\"", StringComparison.Ordinal))));
        Assert.Equal((true, "加合计"), (reviews.Changes.OfChat, reviews.Changes.Title));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        Assert.Equal(["它改的 1 个", "你原来没提交、带进来的 1 个"], review.Rows.OfType<DiffRow.Heading>().Select(h => h.Text));
        Assert.Equal("heading 它改的 1 个, file 8, hunk 0, line 1, line 2, heading 你原来没提交、带进来的 1 个, file 1", Keys(review));
        // A list cut short does not say how many there are.
        total = 900;
        await review.Retry();
        Assert.Equal(["它改的", "你原来没提交、带进来的"], review.Rows.OfType<DiffRow.Heading>().Select(h => h.Text));
        // It goes to the one person, by name.
        review.Edit(2);
        review.Type(2, "改这里");
        review.Add(2);
        await review.Send(Reviews.Lead);
        Assert.Equal($"已发给{record.Who(Reviews.Lead).Person.Name}", review.Sent);
    });

    [Fact]
    public void Only_the_search_the_person_stopped_at_is_read() => Run(async () =>
    {
        var (service, _, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        await Task.WhenAll(review.Search("n"), review.Search("no"), review.Search("none"));
        Assert.Equal(2, service.Count($"GET {Diff}"));
        Assert.Empty(review.Rows);
        Assert.Equal("找到 0 个文件", review.List!.Heading(true));
    });

    [Fact]
    public void A_diff_that_cannot_be_read_says_so_and_can_be_read_again() => Run(async () =>
    {
        var (service, _, reviews) = Opened(Of("d"));
        var works = service.Answers[Diff];
        service.Says(Diff, """{"message":"没有"}""", HttpStatusCode.NotFound);
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        Assert.Equal("读不了这个 diff", review.Failure!.Context);
        service.Says(Diff, """{"files":[],"total":0,"matched":0}""");
        await review.Retry();
        Assert.Equal("这个 diff 是空的", review.Failure!.Title);
        service.Answers[Diff] = works;
        await review.Retry();
        Assert.Null(review.Failure);
        Assert.NotEmpty(review.Rows);
    });

    [Fact]
    public void A_file_that_cannot_be_read_folds_and_is_asked_for_again() => Run(async () =>
    {
        var (service, record, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        var works = service.Answers[Diff];
        service.Says(Diff, """{"message":"没有"}""", HttpStatusCode.NotFound);
        await review.Turn(8);
        Assert.Equal("读不了这个文件的改动", record.Root.Toast);
        Assert.EndsWith("line 2, file 8", Keys(review), StringComparison.Ordinal);
        service.Answers[Diff] = works;
        await review.Turn(8);
        Assert.EndsWith("line 12", Keys(review), StringComparison.Ordinal);
    });

    [Fact]
    public void What_is_typed_on_a_line_stays_when_the_person_goes_to_another() => Run(async () =>
    {
        var (_, _, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        review.Edit(1);
        review.Type(1, "为什么删");
        review.Edit(2);
        Assert.Equal("file 1, hunk 0, line 1, comment 1, line 2, box 2, file 8", Keys(review));
        Assert.Contains(new DiffRow.Comment(1, "为什么删", Added: false), review.Rows);
        Assert.Equal(0, review.Comments);
        review.Add(2);
        Assert.Equal(0, review.Comments); // Nothing typed is no comment.
        review.Edit(1);
        Assert.Equal("为什么删", review.Draft(1));
        review.Add(1);
        Assert.Equal((1, null), (review.Comments, review.Editing));
        review.Edit(1);
        review.Type(1, "别的");
        review.Leave(1);
        Assert.Contains(new DiffRow.Comment(1, "为什么删", Added: true), review.Rows);
        review.Remove(1);
        Assert.False(review.Unsent);
    });

    [Fact]
    public void Nobody_to_hear_it_there_is_nothing_to_write_on() => Run(async () =>
    {
        var (_, _, reviews) = Opened(Of("d"), heard: false);
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        review.Edit(1);
        Assert.Null(review.Editing);
    });

    [Fact]
    public void Comments_go_as_the_servers_message_and_stay_when_it_did_not_arrive() => Run(async () =>
    {
        var (service, record, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        foreach (var (line, text) in new[] { (2, " 改名 "), (1, "留着") })
        {
            review.Edit(line);
            review.Type(line, text);
            review.Add(line);
        }
        review.Summary = "总的还行";
        record.Arrives = false;
        await review.Send("m1");
        Assert.Equal((2, "总的还行", null), (review.Comments, review.Summary, review.Sent));
        record.Arrives = true;
        await Task.WhenAll(review.Send("m1"), review.Send("m1"));
        Assert.Equal(Json.Parse("""{"path":"d","summary":"总的还行","comments":[{"line":1,"text":"留着"},{"line":2,"text":"改名"}]}"""), service.Sent[^1].Body);
        Assert.Equal(2, record.Sent.Count);
        Assert.Equal(Json.Parse("""{"type":"message","subtask":"","member":"m1","text":"审阅意见"}"""), record.Sent[^1]);
        Assert.Equal((0, "", "已发给小明"), (review.Comments, review.Summary, review.Sent));
    });

    [Fact]
    public void The_diff_written_on_stays_until_it_is_sent_though_a_newer_one_came() => Run(async () =>
    {
        var (_, record, reviews) = Opened(Of("old", "run_changes"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        review.Edit(1);
        review.Type(1, "改");
        reviews.Show(new(View(Of("new", "run_changes", 9) + "," + Of("sub"))));
        Assert.Equal("old", reviews.Shown!.Path);
        reviews.Ask(reviews.Changes.Diffs[1]);
        Assert.Equal("sub", reviews.Shown!.Path);
        reviews.Ask(reviews.Changes.Diffs[0]);
        Assert.Equal("old", reviews.Shown!.Path);
        review.Add(1);
        await review.Send(Reviews.Lead);
        Assert.Equal(("new", "已发给负责人"), (reviews.Shown!.Path, record.Root.Toast));
    });

    [Fact]
    public void A_diff_saved_again_is_read_again_with_what_was_written_on_it() => Run(async () =>
    {
        var (_, _, reviews) = Opened(Of("d"));
        var review = reviews.Of(reviews.Shown!);
        await review.Begin();
        review.Edit(2);
        review.Type(2, "改");
        reviews.Show(new(View(Of("d", seq: 5))));
        var again = reviews.Of(reviews.Shown!);
        Assert.NotSame(review, again);
        Assert.Same(again, reviews.Of(reviews.Shown!));
        Assert.Equal((2, "改"), (again.Editing, again.Draft(2)));
    });

    [Fact]
    public void The_view_says_who_did_it_what_it_is_called_and_what_a_chat_edited()
    {
        var view = Json.Parse("""
            {"subtasks":[{"id":"T1","member":"m1","title":"写"},{"id":"T2","member":"lead","title":"改"}],"diffs":{"7":[{"path":"C:\\w\\a.cs","lines":[]}]},
             "sessions":{"member:lead":{"edited":[{"path":"C:\\w\\a.cs","added":2,"removed":1,"changes":[{"seq":7,"index":0},{"seq":9,"index":0}]}]}}}
            """);
        var changes = new Changes(view);
        Output Diff(string subtask, string kind) => new(Json.Of(("subtask", subtask), ("kind", kind), ("name", "n")));
        Assert.Equal("m1", changes.Doer(Diff("T1", "subtask_changes")));
        Assert.Null(changes.Doer(Diff("T2", "subtask_changes")));
        Assert.Null(changes.Doer(Diff("", "run_changes")));
        Assert.Equal(("T1 写", "整个任务"), (changes.Label(Diff("T1", "subtask_changes")), changes.Label(Diff("", "run_changes"))));
        Assert.Single(changes.Edited.Single().Edits);
    }
}
