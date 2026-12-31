using Janus.Base;

namespace Janus.Tests;

public sealed class BaseTests
{
    [Fact]
    public void A_number_or_an_answer_that_is_missing_is_written_as_null()
    {
        int? count = null;
        double? share = null;
        bool? open = null;
        Assert.Equal("""{"count":null,"share":null,"open":null,"there":3}""", Json.Of(("count", count), ("share", share), ("open", open), ("there", (int?)3)).ToString());
    }

    /// <summary>Git's shell and Node give a program they start both `Path` and `PATH`.</summary>
    [Fact]
    public void Two_variables_whose_names_differ_only_in_case_are_the_one_windows_finds()
    {
        var both = new System.Collections.Hashtable { ["Path"] = "a", ["PATH"] = "b", ["HOME"] = "h" };
        var env = Env.Of(both, name => name.Equals("path", StringComparison.OrdinalIgnoreCase) ? "b" : throw new InvalidOperationException(name));
        Assert.Equal((2, "b", "h"), (env.Count, env["path"], env["Home"]));
        // Gone since it was listed: one of the two all the same.
        Assert.True(Env.Of(both, _ => null)["PATH"] is "a" or "b");
    }

    [Theory]
    [InlineData("~", @"C:\Users\me")]
    [InlineData("~/code/账本", @"C:\Users\me\code\账本")]
    [InlineData(@"~\code", @"C:\Users\me\code")]
    [InlineData("D:/work/a.md", @"D:\work\a.md")]
    [InlineData(@"C:\Users\me\.codex", @"C:\Users\me\.codex")]
    // One of a folder already known, one that only begins alike, one of another computer: as they are.
    [InlineData("src/a.md", "src/a.md")]
    [InlineData("~notes.md", "~notes.md")]
    [InlineData(@"\\server\share\a.md", @"\\server\share\a.md")]
    public void A_path_is_written_whole_as_windows_has_it(string path, string written) => Assert.Equal(written, Format.Path(path, @"C:\Users\me"));

    [Fact]
    public void Json_reads_what_is_there_and_null_for_what_is_not()
    {
        var j = Json.Parse("""{"n":3,"s":"x","list":[1,"a",null],"deep":{"b":true},"large":12345678901,"half":0.5}""");
        Assert.Equal(3, j["n"].Int);
        Assert.Equal("3", j["n"].Str);
        Assert.Equal("12345678901", j["large"].Str);
        Assert.Null(j["large"].Int);
        Assert.Equal("0.5", j["half"].Str);
        Assert.True(j["deep"]["b"].Truthy);
        Assert.Equal(["1", "a", ""], j["list"].Strings);
        Assert.True(j["nothing"]["at"][4]["all"].IsNull);
        Assert.Null(j["n"].String);
    }

    [Fact]
    public void Json_is_equal_by_what_it_holds_whatever_the_order_of_its_fields()
    {
        Assert.Equal(Json.Parse("""{"a":1,"b":[true,null]}"""), Json.Parse("""{"b":[true,null],"a":1.0}"""));
        Assert.NotEqual(Json.Parse("""{"a":1}"""), Json.Parse("""{"a":1,"b":null}"""));
        var round = Json.Of(("文字", "a\"\n\u2028"), ("n", 2), ("none", Json.Null));
        Assert.Equal(round, Json.Parse(round.Utf8()));
    }

    [Fact]
    public void Words_with_values_find_their_english_by_the_key_the_mac_app_writes()
    {
        using var english = new InLanguage(AppLanguage.English);
        Assert.Equal("Retry", L.Text("重试"));
        Assert.Equal("Sessions: 3", L.Text($"{3} 个会话"));
        // Swift wrote this one with `%d`.
        Assert.Equal("The Janus service exited (code 7)", L.Text($"Janus 服务退出了（退出码 {7}）"));
        Assert.Equal("没有英文的话", L.Text("没有英文的话"));
        // Every value a constant, as where a view goes in the sentence.
        const string where = "\uFFFC", person = "\uFFFD";
        Assert.Equal($"In {where} for {person}", L.Text($"在 {where} 里，交给 {person}"));
    }

    [Fact]
    public void Words_in_chinese_are_as_they_are_written()
    {
        using var chinese = new InLanguage(AppLanguage.Chinese);
        Assert.Equal("展开 100% 的项目", L.Text($"展开 {"100% 的项目"}"));
        Assert.Equal("进度 50%", L.Text($"进度 {50}%"));
    }

    /// <summary>A name is set in a Chinese sentence as the service sets it (`joined_zh`), whatever the code wrote around it.</summary>
    [Theory]
    [InlineData("账本", "在账本里新建", "账本归档了")]
    [InlineData("ledger", "在 ledger 里新建", "ledger 归档了")]
    [InlineData("研发A组", "在研发A组里新建", "研发A组归档了")]
    [InlineData("前端 v2", "在前端 v2 里新建", "前端 v2 归档了")]
    [InlineData("~/账本", "在 ~/账本 里新建", "~/账本归档了")]
    [InlineData("", "在  里新建", "归档了")]
    public void Names_are_spaced_in_a_chinese_sentence(string name, string spaced, string tight)
    {
        using (new InLanguage(AppLanguage.Chinese))
        {
            Assert.Equal((spaced, tight), (L.Text($"在 {name} 里新建"), L.Text($"{name}归档了")));
        }
        using (new InLanguage(AppLanguage.English)) Assert.Equal($"New in {name}", L.Text($"在 {name} 里新建"));
    }

    [Fact]
    public void Only_a_name_against_words_is_spaced()
    {
        using var chinese = new InLanguage(AppLanguage.Chinese);
        // Two values set apart stay so; two side by side are set as one would write them.
        Assert.Equal(("审阅 账本", "给 Codex"), (L.Spaced("%@ %@", ["审阅", "账本"]), L.Spaced("%@%@", ["给", "Codex"])));
        Assert.Equal("项目主控：做完了", L.Spaced("%@：%@", ["项目主控", "做完了"]));
        Assert.Equal("打开 「账本」 · 3 件", L.Spaced("打开 %@ · %lld 件", ["「账本」", "3"]));
    }

    [Fact]
    public void A_translation_may_say_the_values_in_another_order()
    {
        Assert.Equal("b then a, 100%", L.Fill("%2$@ then %1$@, 100%%", ["a", "b"]));
        var table = L.Table("/* note */\n\"第 %d 个\" = \"No. %d\";\n\"a\\\"b\\n\" = \"c\\\\\";\n");
        Assert.Equal("No. %d", table["第 %lld 个"]);
        Assert.Equal("c\\", table["a\"b\n"]);
    }

    [Fact]
    public void Settings_come_back_and_a_broken_file_is_as_none()
    {
        using var home = new Scratch();
        var path = Path.Combine(home.Path, "data", "app", "settings.json");
        new Defaults(path).Set("janus.sidebarFolded", Json.List(["a", "b"]));
        Assert.Equal(["a", "b"], new Defaults(path).Strings("janus.sidebarFolded"));
        File.WriteAllText(path, "{ half");
        var broken = new Defaults(path);
        Assert.False(broken.Bool("janus.sidebarFolded"));
        broken.Set("x", true);
        Assert.True(new Defaults(path).Bool("x"));
    }

    [Fact]
    public void An_older_read_does_not_land_over_a_newer_one()
    {
        var order = new ReadOrder();
        int first = order.Begin("a"), second = order.Begin("a");
        Assert.True(order.Land("a", second));
        Assert.False(order.Land("a", first));
        Assert.True(order.Land("b", order.Begin("b")));
    }

    [Fact]
    public void A_problem_keeps_the_buttons_it_knows_and_leaves_out_the_others()
    {
        var p = Problem.Of(Json.Parse("""{"title":"额度用完","fix":"换一个","owner":"user","actions":[{"label":"去设置","to":{"kind":"open","place":"agents"}},{"label":"新做法","to":{"kind":"teleport"}},{"label":"坏链接","to":{"kind":"link","url":"no"}}],"extra":{}}"""));
        Assert.Equal(Problem.Party.User, p!.Owner);
        Assert.Equal(["去设置"], p.Actions.Select(a => a.Label));
        Assert.Null(Problem.Of(Json.Parse("\"text\"")));
    }

    [Fact]
    public void A_problem_reported_in_english_has_no_chinese_punctuation()
    {
        using var english = new InLanguage(AppLanguage.English);
        Assert.Equal("Install failed: No network\nTry again", (new Problem("No network", "Try again", "") { Context = "Install failed" }).Report);
    }

    [Fact]
    public void A_panel_leaves_the_conversation_room_and_goes_over_it_where_there_is_none()
    {
        Assert.False(PanelRoom.Narrow(820));
        Assert.True(PanelRoom.Narrow(819));
        Assert.Equal(440, PanelRoom.Side(1000));
        Assert.Equal(412, PanelRoom.Side(820));
        Assert.Equal(520, PanelRoom.Side(1600));
        Assert.Equal(480, PanelRoom.Side(700));
        Assert.Equal(400, PanelRoom.Side(400));
        // Wider for tabs that need it, while the conversation keeps enough; over the conversation, as wide as the page at most.
        Assert.Equal(500, PanelRoom.Side(1000, 500));
        Assert.Equal(440, PanelRoom.Side(1000, 300));
        Assert.Equal(520, PanelRoom.Side(1000, 900));
        Assert.Equal(412, PanelRoom.Side(820, 500));
        Assert.Equal(510, PanelRoom.Side(700, 510));
        Assert.Equal(400, PanelRoom.Side(400, 510));
    }
}
