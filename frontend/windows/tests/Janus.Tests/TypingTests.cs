using Janus.Base;

namespace Janus.Tests;

/// <summary>The input method's half of a composer: pinyin on its way is in nobody's draft, is not written over and is not sent.</summary>
public sealed class TypingTests
{
    [Fact]
    public void Letters_being_composed_are_no_draft_and_are_not_sent()
    {
        var typing = new Typing();
        Assert.True(typing.Typed("看"));
        typing.Began();
        Assert.False(typing.Typed("看ni'hao"));
        Assert.Equal("看", typing.Draft);
        Assert.False(typing.Sends(SendKey.Enter, shift: false, control: false));
        Assert.False(typing.Sends(SendKey.ControlEnter, shift: false, control: true));
        Assert.Equal("看你好", typing.Ended("看你好"));
        Assert.True(typing.Sends(SendKey.Enter, shift: false, control: false));
    }

    [Fact]
    public void What_the_app_wants_to_write_waits_for_the_composition()
    {
        var typing = new Typing();
        typing.Began();
        Assert.False(typing.Write("没发出去的话"));
        Assert.Equal("没发出去的话\n你", typing.Ended("你"));
        Assert.True(typing.Write("好"));
        Assert.False(typing.Write("好"));
    }

    /// <summary>The page shows the draft again whenever something else of it changed.</summary>
    [Fact]
    public void The_draft_shown_again_changes_nothing()
    {
        var typing = new Typing();
        typing.Typed("看");
        typing.Began();
        Assert.False(typing.Write("看"));
        Assert.Equal("看你好", typing.Ended("看你好"));
    }

    /// <summary>Ctrl+Backspace deletes a word: held until the field is empty, it does not go on to refuse what waits.</summary>
    [Fact]
    public void Only_a_key_pressed_anew_in_an_empty_field_answers()
    {
        var typing = new Typing();
        Assert.True(typing.Answers("", control: true, repeated: false));
        Assert.False(typing.Answers("两个 词", control: true, repeated: false));
        Assert.False(typing.Answers("", control: true, repeated: true));
        Assert.False(typing.Answers("", control: false, repeated: false));
        typing.Began();
        Assert.False(typing.Answers("", control: true, repeated: false));
    }

    [Theory]
    [InlineData(SendKey.Enter, false, false, true)]
    [InlineData(SendKey.Enter, true, false, false)]
    [InlineData(SendKey.Enter, false, true, true)]
    [InlineData(SendKey.ControlEnter, false, false, false)]
    [InlineData(SendKey.ControlEnter, false, true, true)]
    public void Enter_sends_as_the_person_chose(SendKey key, bool shift, bool control, bool sends) => Assert.Equal(sends, new Typing().Sends(key, shift, control));
}
