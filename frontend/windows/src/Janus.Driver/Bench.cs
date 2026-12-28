using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Driver;

/// <summary>What the person answers and reviews in a record, on a page of its own over the window's until the conversation shows it. It reads the record from the
/// real service and follows it as a conversation does (`part requests`, `part changes`).</summary>
internal sealed partial class Bench : View, IRecord, IStreamListener
{
    private readonly string id, session;
    private readonly KeyedPanel cards = new() { Spacing = 12 };
    private readonly Asks asks;
    private readonly Reviews reviews;
    private readonly SideWindows windows = new();
    private readonly ChangesPane? changes;
    private readonly ReadOrder order = new();
    private Json members = Json.Null, view = Json.Null;

    public Bench(AppStore root, string id, Owner owner, string session, bool reviewing)
    {
        (Root, this.id, this.session, Path) = (root, id, session, owner.Path(id));
        asks = new(this);
        reviews = new(this);
        // The panel is as wide as the conversation's gives it.
        if (reviewing) changes = new(reviews, windows, owner == Owner.Solo) { Width = 480, HorizontalAlignment = HorizontalAlignment.Right };
        Content = changes is null ? new ScrollViewer { Content = cards, Background = Theme.Pane, Padding = new(20) } : new Border { Child = changes, Background = Theme.Pane };
        root.Listen(this);
        _ = Read();
    }

    public AppStore Root { get; }
    public string Path { get; }
    public string Folder => view["run"]["workdir"].Str;
    public string? OpenedSession { get; private set; }

    public Speaker Who(string member)
    {
        var known = members.Array.FirstOrDefault(m => m["id"].Str == member) ?? Json.Null;
        var line = view["members"].Array.FirstOrDefault(m => m["id"].Str == member) ?? Json.Null;
        return new(new(member, known["name"].String ?? member, line["hue"].Named(Hue.Grey), false, null), known["lead"].Truthy);
    }

    public void OpenSession(string session) => OpenedSession = session;

    public async Task<bool> Act(Json body)
    {
        body = body.With("commandId", Guid.NewGuid().ToString());
        for (var again = true; ; again = false)
        {
            try
            {
                var answer = await Root.Api.Post($"{Path}/actions", body.With("expectedSequence", view["seq"]));
                if (answer["note"].String is { } note) Root.Show(note);
                return true;
            }
            catch (ApiException e) when (e.Status == 409 && again) { await Read(); }
            catch (ApiException e)
            {
                Root.Fail(e);
                return false;
            }
        }
    }

    public Task Heard(StreamNotice notice) => notice is StreamNotice.Event { RecordId: var a } && a == id || notice is StreamNotice.Run { Id: var b } && b == id ? Read() : Task.CompletedTask;

    public Task ReadAll() => Read();

    private async Task Read()
    {
        var n = order.Begin("view");
        try
        {
            if (members.IsNull) members = (await Root.Api.Get($"{Path}?events=0"))["run"]["snapshot"]["members"];
            var read = await Root.Api.Get($"{Path}/view?session={Api.Q(session)}&events=1");
            if (!order.Land("view", n)) return;
            view = read;
        }
        catch (ApiException e)
        {
            Root.Fail(e);
            return;
        }
        var open = Cards.ToList();
        asks.Show(open, view["seq"].Int ?? 0);
        reviews.Show(new(view));
        cards.Show(open.Select(c => new Keyed(c.Key, c, () => new RequestCard(asks, c, docked: true, showAsked: () => { },
            diffs: [.. view["diffs"][$"{c.Seq}"].Array.Select(CallDiff.Of)]))));
    }

    private IEnumerable<AskCard> Cards => view["cards"].Array.Select(c => new AskCard(c));

    /// <summary>For `state`: the cards, and for each what the app would do with it now.</summary>
    public Json State => Json.Of(("record", id), ("openedSession", OpenedSession), ("whole", Json.List(Buttons.Whole(this).Select(n => (Json)n))),
        ("cards", Json.List(Cards.Select(c => Json.Of(("key", c.Key), ("kind", c.Json["kind"]), ("title", c.Title), ("note", asks.Note(c)), ("open", asks.Open(c)), ("sent", asks.Sent(c)),
            ("missing", Json.List(asks.Missing(c).Select(m => (Json)m))))))), ("review", Review));

    /// <summary>The diff under review: its rows as the page draws them, and how many of them are made.</summary>
    private Json Review
    {
        get
        {
            if (changes is null) return Json.Null;
            var edited = Json.List(reviews.Changes.Edited.Select(f => Json.Of(("path", f.Path), ("added", f.Added), ("removed", f.Removed), ("edits", f.Edits.Count))));
            if (reviews.Shown is not { } output) return Json.Of(("edited", edited));
            var review = reviews.Of(output);
            var list = changes.Diff?.List;
            return Json.Of(("path", output.Path), ("label", reviews.Changes.Label(output)), ("total", review.List?.Total), ("matched", review.List?.Matched), ("heading", review.List?.Heading(review.Query.Length > 0)),
                ("searchable", review.List?.Searchable(review.Query)), ("problem", review.Failure?.Json ?? Json.Null), ("editing", review.Editing), ("comments", review.Comments), ("sent", review.Sent),
                ("files", Json.List((review.List?.Files ?? []).Select(f => Json.Of(("id", f.Id), ("path", f.Path), ("cut", f.Cut),
                    ("shown", f.Hunks is { } hunks ? hunks.Sum(h => h.Lines.Count) : Json.Null))))),
                ("rows", review.Rows.Count), ("drawn", list?.ItemsPanelRoot?.Children.Count), ("window", windows.Page(output.Path) is not null), ("edited", edited));
        }
    }

    /// <summary>Press a row of the diff, on screen or not, as assistive technology does.</summary>
    public async Task Press(string key)
    {
        var list = changes?.Diff?.List ?? throw new InvalidOperationException("no diff on screen");
        var row = list.Items.OfType<DiffRow>().FirstOrDefault(r => r.Key == key) ?? throw new InvalidOperationException($"no row 「{key}」");
        list.ScrollIntoView(row);
        await Task.Delay(200);
        var peer = ((ItemsControlAutomationPeer)FrameworkElementAutomationPeer.CreatePeerForElement(list)).CreateItemAutomationPeer(row);
        if (peer.GetPattern(PatternInterface.Invoke) is not IInvokeProvider press) throw new InvalidOperationException($"「{key}」 cannot be pressed");
        press.Invoke();
    }

    /// <summary>The page of the window the diff is reviewed in.</summary>
    public FrameworkElement Window => reviews.Shown is { } output && windows.Page(output.Path) is { } page ? page : throw new InvalidOperationException("no window for the diff");

    /// <summary>The first approval, answered as its keys do it.</summary>
    public void AnswerDocked(bool deny)
    {
        if (Cards.FirstOrDefault(c => c.Kind == AskCard.Kinds.Approval) is { } card) asks.AnswerDocked(card, deny);
    }
}
