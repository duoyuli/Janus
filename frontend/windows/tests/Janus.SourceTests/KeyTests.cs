namespace Janus.SourceTests;

/// <summary>A key of the app's own is in one of the two tables the settings list it from (`KeyList`): `WindowCommand.All` and `PageKey`. Written on a page, it would work and never be listed.</summary>
public sealed class KeyTests
{
    private static readonly (string Name, string Text)[] Files = [.. Sources.Files("src", ".cs").Where(f => !f.Name.StartsWith("src/Janus.Driver/", StringComparison.Ordinal))];

    private static IEnumerable<string> Lines(params string[] words) =>
        from file in Files
        from line in Sources.Code(file.Text)
        where words.Any(w => line.Text.Contains(w, StringComparison.Ordinal))
        select $"{file.Name}:{line.Number} {line.Text.Trim()}";

    /// <summary>Esc says the same in any app, and so does Ctrl+W on a window of its own.</summary>
    [Fact]
    public void An_accelerator_is_made_of_a_table()
    {
        var made = Lines("new KeyboardAccelerator", "KeyboardAccelerators.Add(new").ToList();
        Assert.NotEmpty(made);
        Assert.DoesNotContain(made, l => !l.Contains("Key = VirtualKey.Escape }", StringComparison.Ordinal) && !l.StartsWith("src/Janus.Design/SideWindows.cs", StringComparison.Ordinal));
        var read = Lines("Pressing.Accelerator(", "Pressing.Is(").ToList();
        Assert.NotEmpty(read);
        Assert.DoesNotContain(read, l => !l.Contains("PageKey.", StringComparison.Ordinal) && !l.Contains("command.Keys", StringComparison.Ordinal) && !l.StartsWith("src/Janus.Runs/ReplayBar.cs", StringComparison.Ordinal));
    }

    /// <summary>Where a part hears the keys itself. Each file named here takes only keys the list leaves out.</summary>
    [Fact]
    public void Keys_heard_by_a_part_are_in_a_table()
    {
        string[] free =
        [
            "Janus.Design/Fields.cs", // the send key, a setting over the list; ↩ and Backspace that answer are the window's (`WindowCommand.By.Field`)
            "Janus.Design/RenameField.cs", "Janus.Design/SheetFrame.cs", "Janus.Settings/SettingsView.cs", "Janus.Review/DiffPane.cs", // Enter and Esc
            "Janus.Settings/GeneralPage.cs", "Janus.Settings/HostEnvPart.cs", "Janus.Employees/EmployeeForm.cs", "Janus.Steward/ChannelSection.cs", // Enter in a field
            "Janus.People/PeopleList.cs", // ↓ from the search into the list
            "Janus.Session/SuggestionsView.cs", // the arrows, Tab, Enter and Esc of the open suggestions
            "Janus.Session/Transcript.cs", "Janus.Shell/MainWindow.cs", // that a key was pressed, not which
        ];
        var hears = Files.Where(f => Sources.Code(f.Text).Any(l => l.Text.Contains("KeyDown", StringComparison.Ordinal) || l.Text.Contains("case VirtualKey.", StringComparison.Ordinal))).ToList();
        Assert.Empty(free.Except(hears.Select(f => f.Name["src/".Length..])));
        Assert.Empty(from file in hears
                     where !free.Contains(file.Name["src/".Length..])
                     from line in Sources.Code(file.Text)
                     where line.Text.Contains("VirtualKey.", StringComparison.Ordinal) && !line.Text.Contains("VirtualKey.Escape", StringComparison.Ordinal)
                     select $"{file.Name}:{line.Number} {line.Text.Trim()}");
    }

    /// <summary>The list says what works: every key of a page is taken by one.</summary>
    [Fact]
    public void Every_page_key_is_used()
    {
        var table = Files.Single(f => f.Name == "src/Janus.State/KeyList.cs").Text;
        var named = Sources.Code(table).Where(l => l.Text.Contains("public static readonly PageKey ", StringComparison.Ordinal)).Select(l => l.Text.Split("PageKey ")[1].Split(' ')[0]).ToList();
        Assert.NotEmpty(named);
        var code = string.Concat(Files.Where(f => f.Name != "src/Janus.State/KeyList.cs").Select(f => f.Text));
        Assert.DoesNotContain(named, n => !code.Contains($"PageKey.{n}", StringComparison.Ordinal));
    }
}
