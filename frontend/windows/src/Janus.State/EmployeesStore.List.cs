using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Who is in the list of Settings › 数字员工和团队, in its order, and what is done to many of them at once.</summary>
public sealed partial class EmployeesStore
{
    /// <summary>Which of them the list shows.</summary>
    public enum Part { All, Idle, Spare }

    public Part Of { get; set => Set(ref field, value); }

    /// <summary>Words in their name or duty.</summary>
    public string Query { get; set => Set(ref field, value); } = "";

    private bool Keeps(Employee e)
    {
        var words = Query.Trim();
        return Of switch { Part.Idle => e.Idle, Part.Spare => e.Spare, _ => true } && (words.Length == 0 || root.Found(new(One.Kind.Employee, e.Id), words));
    }

    private IEnumerable<EmployeeGroup> Groups => root.Setup?.Groups ?? [];

    /// <summary>The groups with who is listed in each, in the order the server gives (those most at work lately first).</summary>
    public IReadOnlyList<(string Group, IReadOnlyList<Employee> Employees)> Sections =>
        [.. from g in Groups let listed = g.Employees.Select(root.Employee).OfType<Employee>().Where(Keeps).ToList() where listed.Count > 0 select (g.Name, (IReadOnlyList<Employee>)listed)];

    /// <summary>The archived ones, under everyone else.</summary>
    public IReadOnlyList<Employee> Archived => Of == Part.All ? [.. root.Employees.Where(e => e.Archived && Keeps(e))] : [];

    /// <summary>The one the page shows: the one chosen, else the first there is.</summary>
    public Employee? Shown => root.Employee(root.SettingsEmployee ?? "") ?? Groups.SelectMany(g => g.Employees).Select(root.Employee).FirstOrDefault(e => e is not null) ?? (root.Employees.Count > 0 ? root.Employees[0] : null);

    /// <summary>Who comes after <paramref name="id"/> in the list as it is shown, or before it at the end; the first when it is not listed.</summary>
    internal string? Next(string id)
    {
        List<string> listed = [.. Sections.SelectMany(s => s.Employees).Concat(Archived).Select(e => e.Id)];
        var at = listed.IndexOf(id);
        return at < 0 ? listed.FirstOrDefault() : at + 1 < listed.Count ? listed[at + 1] : at > 0 ? listed[at - 1] : null;
    }

    /// <summary>Whether the server took it.</summary>
    public async Task<bool> RenameGroup(string from, string to) => await root.Mutate(a => a.Post("/api/employee-groups/rename", Json.Of(("from", from), ("to", to))), then: root.LoadSetup) is not null;

    /// <summary>Put a whole group on one Agent; each takes the Agent's default model unless it was on it already.</summary>
    public async Task BindGroup(string group, string agent)
    {
        if (await root.Mutate(a => a.Post("/api/employee-groups/bind", Json.Of(("group", group), ("agent", agent))), then: root.LoadSetup) is { } bound)
            root.Show(L.Text($"{AppStore.GroupTitle(group)} 的 {bound.Array.Count} 位数字员工改用 {root.Agent(agent)?["name"].Str ?? agent}"));
    }

    // MARK: What 招聘顾问 suggests

    /// <summary>What 招聘顾问 suggests to merge and to archive (`GET /api/employees/tidy`).</summary>
    public Loadable<Json> Tidy { get; private set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>They are looked at, not only counted.</summary>
    public bool TidyOpen { get; set; }

    /// <summary>How each one's subtasks went lately, in words, by employee id.</summary>
    public Json Stats { get; private set => Set(ref field, value); } = Json.Null;

    /// <summary>The page came on screen.</summary>
    public Task Opened() => Task.WhenAll(LoadTidy(), LoadStats());

    private Task LoadTidy() => root.Load("employees.tidy", "/api/employees/tidy", L.Text("读取整理建议失败"), () => Tidy, t => Tidy = t, j => j);

    private async Task LoadStats()
    {
        try { Stats = (await root.Api.Get("/api/employees/stats"))["employees"]; }
        catch (ApiException)
        {
            // Its line stays away; it is asked for again with the employees.
        }
    }

    /// <summary>Do suggestion <paramref name="n"/> of the list, or let it go.</summary>
    public async Task SettleTidy(int n, bool accept)
    {
        var said = await root.Mutate(a => a.Post($"/api/employees/tidy/{n}", Json.Of(("accept", accept))), then: () => Task.WhenAll(root.LoadSetup(), LoadTidy()));
        if (said?["text"].String is { } text) root.Show(text);
    }

    /// <summary>Accept suggestion <paramref name="s"/>. A merge says all it changes before it is made: who takes whose place where, and the duty it writes.</summary>
    public async Task AcceptTidy(Json s)
    {
        if (!s["merge"].IsNull)
        {
            var (from, into) = (string.Join(L.Text("、"), s["merge"]["from"].Array.Select(p => p["name"].Str)), s["merge"]["into"]["name"].Str);
            var what = L.Text($"团队预设、项目和值班里的 {from} 都换成 {into}。{from} 归档，随时能恢复。");
            if (s["merge"]["duty"].String is { } duty)
            {
                what += "\n\n" + L.Text($"{into} 的职责改成：\n{duty}");
                if (root.Employee(s["merge"]["into"]["id"].Str)?.Duty is { Length: > 0 } now) what += "\n\n" + L.Text($"原来是：\n{now}");
            }
            if (!await root.Services.Effects.Ask(new(L.Text($"把 {from} 并进 {into}？"), what, s["action"].Str))) return;
        }
        await SettleTidy(s["n"].Int ?? 0, accept: true);
    }

    /// <summary>Have 招聘顾问 look through the list, in a chat of its own; what it suggests shows over the list.</summary>
    public async Task AskTidy()
    {
        if (await root.Mutate(a => a.Post("/api/employees/tidy/ask", Json.Of([]))) is not { } chat) return;
        await root.LoadSidebar();
        root.Open(new Screen.Record(chat["id"].Str, Owner.Solo));
    }
}
