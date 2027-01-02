<div align="center">

<img src="docs/assets/icon.png" width="112" alt="The Janus app icon: a gate with two faces">

# Janus

**One person, a whole team of agents**

Say what you want. Janus puts coding agents like Codex and Claude Code to work on it together,<br>
and has someone else pick the result apart before it reaches you.<br>
However much there is to do, you only have to talk to one person: the Project Hub.<br>
Away from your computer? Tell the Steward on WeChat, Feishu (Lark) or Telegram,<br>
and you can still hand out work, make the call and get the result.

<sub>Born from vision, proven by challenge</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
![macOS 15 or later, Apple silicon](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)
![Windows 11](https://img.shields.io/badge/Windows%2011-x64-555)

[English](README.md) · [中文](README.zh-CN.md)

**[Download for macOS or Windows](https://github.com/duoyuli/Janus/releases/latest)** · [Website](https://janus.liduoyu.site/) · [Get started](#get-started) · [One job, start to finish](#one-job-start-to-finish) · [The Project Hub](#the-project-hub) · [The Steward](#the-steward) · [FAQ](#faq) · [Changelog](CHANGELOG.md)

</div>

Janus is a native app for macOS and Windows. It runs on your own computer, with the agent accounts you already have. There is nothing to sign up for, and it is open source under the MIT License. Connect an agent, pick a folder, say what needs doing, and you're off.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo/demo-en-dark.gif">
    <img src="docs/assets/demo/demo-en-light.gif" width="880" alt="An animated demo of Janus: a goal is written in a project and handed to a team; the lead splits it into subtasks with acceptance criteria, digital employees get to work and another one critiques the result; the lead asks you a single question; the delivery card opens with the conclusion; the inbox gathers what every project needs from you; the Steward remembers what you promised; asked to get some links fixed, it drafts the work for the Project Hub, who gives it to Claude Code, merges it and reports back">
  </picture>
</p>

## The problem is organization, not the model

A single coding agent is already very good. Run four at once and you become their manager: carrying one agent's work to another for review, deciding who fixes what the review turned up, restarting the one that got stuck, and making sure no two of them are editing the same file.

Agents have no ego. They don't fight for credit or defend their work, and they will drop an approach the moment it stops working. But they have failings of their own: they tell you what you want to hear, grade themselves generously, say "done" when it isn't, and forget what you asked for as soon as the session changes.

So Janus gives them an organization that doesn't depend on good behavior:

- **You have one person to talk to.** When there's a lot going on, you talk only to the Project Hub, who hands out the work, checks it and sends it back when it isn't right. Managing them is no longer your job.
- **Someone owns the result.** A lead breaks the goal down, hands out the work, keeps it moving, and answers for the delivery. People working at the same time each have their own files.
- **Nobody grades their own work.** Someone else critiques it first, and whatever is left unresolved is put in front of you. Nobody can take it off the list.
- **What was learned stays.** Decisions and pitfalls are kept with the project, where whoever works on it next can look them up.
- **Your habits are remembered.** The Steward keeps your preferences, and whichever agent does the work gets them.

Janus itself was built by agents. Between the first line of code at the end of October 2026 and December 28 there were more than 3,000 commits and 280 stable releases. Coding agents write, review and merge the code; people set the goals and make the decisions ([how the quality holds up](#how-does-janus-keep-its-own-quality-up)).

## Get started

You need a Mac with Apple silicon running macOS 15 or later, or a PC running Windows 11.

1. **Install it.** Get the installer from [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest).
   - **Mac**: download `Janus-Installer-macOS-<version>.dmg` and drag Janus into Applications. The package isn't signed with an Apple certificate, so if macOS blocks it the first time, go to System Settings › Privacy & Security and click Open Anyway. Janus then walks you through system permissions such as Full Disk Access; you can skip them for now.
   - **Windows**: download `Janus-Installer-Windows-<version>.exe` and open it; no administrator rights are needed. The installer is not signed: if the browser holds it back, choose to keep it; if "Windows protected your PC" appears, choose More info, then Run anyway. Arm PCs run it through Windows' own x64 translation. [What differs from the Mac version](#how-does-the-windows-version-differ-from-the-mac-version).
2. **Connect your agents.** On first launch, Janus gives you a sentence to paste into Claude Code or Codex in your terminal. It proposes a setup, and carries it out once you agree. To do it by hand, add agents in Settings › Agents, where you can copy the model settings and sign-in already on this computer.
3. **Pick a folder and say what needs doing.** That folder is your project: one you already have, a Git repository to clone, or a new empty one.

Just want a look first? Click Watch the Demo: two minutes on demo data, start to finish, with no model and no tokens.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/windows-en-dark.png">
    <img src="docs/assets/screenshots/windows-en-light.png" width="880" alt="Janus on Windows 11 with a team task under way: the timeline has a row for each person; below it, the conversation with the lead is on the left, and the session of the person critiquing the work is on the right">
  </picture>
</p>
<p align="center"><sub>Janus on Windows 11. The other screenshots and the animation on this page are from the Mac version; both work the same way.</sub></p>

## One job, start to finish

You have a bookkeeping project called ledger, and a customer is waiting for a feature: invoices should export as CSV, with tests and API docs to go with it.

### Say it, then say who

No need to work out what to create first. Write what needs doing and choose who does it in the heading. One person makes it a chat, several make it a team task, and the box you type in is the same. When several things come up at once, let the [Project Hub](#the-project-hub) sort out who does what.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/start-en-dark.png">
    <img src="docs/assets/screenshots/start-en-light.png" width="880" alt="The start page of Janus: the heading reads In ledger for Product dev; below it is the box to write in, with the folder and branch, and a note that the team works in this folder itself and commits to main on delivery, then the three people on the team and what each one does">
  </picture>
</p>
<p align="center"><sub>Which project and who does it are both in the heading. Click either one to change it.</sub></p>

**Give it to one · you steer**<br>
It works in the folder, with everything it can do natively. If you have uncommitted work, or something else is changing the folder, it works in a copy that includes what you haven't committed, and brings it back when you say to merge. The plan, the thinking and every tool call are in plain view, screenshots paste straight in, and you can switch the model or permissions at any time.

**Give it to several · you just set the goal**<br>
Choose a saved team, or put one together on the spot. If you have uncommitted work, or something else is changing the folder, the team works in a copy and doesn't touch your files. Go and do something else; you're called in only when a decision is yours.

**Halfway in and one isn't enough · bring in more**<br>
When a chat grows into something bigger, click Bring In and it becomes a team task. The agent you were talking to stays on as the lead, so you don't have to repeat a word. People can also join or leave while a task is under way.

**Not sure what you want yet · just talk**<br>
Open a Temporary Chat that belongs to no project. If it turns into something, move it to one and carry on.

The export, you hand to the team.

### They split up, and you can see it

The lead breaks the goal into three: the CSV serializer, the export endpoint and the docs. Each one says what counts as done, and each goes to whoever suits it. The timeline gives everyone a row, so a glance tells you who is working, who is waiting and what had to be redone. Open anyone's session to watch, put in a word at any point, or take over if you need to.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-en-dark.png">
    <img src="docs/assets/screenshots/session-en-light.png" width="880" alt="A team task in progress in Janus: the timeline at the top has a row for each person, with what they did in their color; below, the conversation with the lead is on the left and the session of the person critiquing the work is on the right">
  </picture>
</p>
<p align="center"><sub>Each color is a person, and each bar is one thing they did.</sub></p>

**You hear about it only when it's your decision**<br>
The lead settles technical trade-offs itself. This time it had just one question: "Exports are capped at 10,000 rows per request. Keep the cap, or add paging for larger ranges?" You click an option and it carries on. Questions, commands that need your approval and finished deliveries all come to one Inbox, whichever project they're from.

**An agent runs out of quota · someone else picks it up**<br>
Only the people using that agent stop. If the lead is one of them, the whole task waits. Janus asks who should take over, with another account of the same agent at the top of the list. If you use Claude Code or Codex with a subscription, Settings shows how much of each quota window is used and when it resets.

**It needs clicking through · let Codex do it**<br>
Codex can see and operate the apps on this computer: it reads windows, clicks buttons and types, so you don't have to describe the screen to it. On a Mac, macOS asks for your permission the first time.

### Before you see it, someone tries to break it

Three parts finished doesn't mean finished. Janus picks someone from the team to critique the result: preferably a person who did none of the work, and ideally one on a different agent. They see your own words and the result, but not how its makers praised it, and every problem they raise has to come with evidence.

This time they found a real one: the export for October left out the invoices from the 31st. It goes back to the person who wrote the endpoint, and once it's fixed there is a second round, in a brand-new session, mainly to confirm that the fixes hold. If the second round still finds something, it is fixed once more and delivered, marked as fixed but not yet confirmed by anyone. The lead can decide not to fix a problem, but has to say why, and can't take it off the list.

### What lands on your desk is a conclusion

"Invoices can now be exported as CSV, with tests and API docs." The delivery card opens with the conclusion, then lists what changed. If nothing is left unresolved, it is already on your branch. Want another change, or want it pushed? Say so in the conversation.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-en-dark.png">
    <img src="docs/assets/screenshots/delivery-en-light.png" width="880" alt="A delivered task in Janus: the timeline at the top has a row for each person; the delivery card gives the conclusion, how many files changed and a question waiting for your decision, and ends by saying it is committed to main; the acceptance criteria of each subtask are on the right">
  </picture>
</p>
<p align="center"><sub>The conclusion first, then the changes. Anything unresolved is on this card too.</sub></p>

**Left unresolved · on a page of its own, waiting for you**<br>
If a problem is still open, a fix hasn't been confirmed by anyone, or something didn't get done, the result stays out of your branch. Janus lists it all on one page, with the evidence and the reasons for not fixing. Answer each item with Fix it or Leave it, and send your answers back together. When you're satisfied, say "merge it" in the conversation: only then does the lead merge it into your branch, and it tells you how to undo that. What those who did the work say they couldn't find or check is on the page too, as Known Gaps; those don't hold the merge.

**More than a few lines can say · you get a web page**<br>
Reports, charts, slides and clickable prototypes are published as an Artifact that opens in your browser. Charts and diagrams show without a network, and pages read well in light, dark and on a phone. Click whatever isn't right and leave a comment there; anything it needs from you is a form. Send each one right away or all of them together: the agent answers under each comment, and the open page moves on to the next version by itself. Earlier versions stay a click away, and you can copy a link to view the page on your phone or another computer (Mac version only).

### Next time, you don't start from zero

**The project remembers · whoever does the work**<br>
A decision like "at most 10,000 rows per export", or the pitfall you just hit, goes into Project Memory. One agent or a whole team can look it up next time, and you can edit it whenever you like. Background that everyone should have before they start goes into Shared Context.

**Loops · someone looks in on schedule**<br>
A Loop is the [hub](#the-project-hub) waking up on a schedule: new issues every hour, or CI every morning. You only write what to look at and when. If all is well, it leaves quietly. If it finds that exports repeat a row when an invoice has two tax lines, it has someone fix that and checks the result. A small change made by one agent is merged into your local branch once checked, and you're told how to undo it; when unsure, it asks you. To only hear about things, say so in the prompt. Checks missed while your computer was asleep are made up once when it wakes.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-en-dark.png">
    <img src="docs/assets/screenshots/project-en-light.png" width="880" alt="The page of the ledger project in Janus: the box at the top goes to Codex by default, with a Project Hub button beside it; on the left, what waits for you and what was done, including a fix for duplicate rows that came from a Loop; on the right, Loops, Project Memory and Shared Context">
  </picture>
</p>
<p align="center"><sub>A project: its work on the left; Loops, memory and Shared Context on the right.</sub></p>

### Different line of work, different team

A **digital employee** is an agent with a name, a job and a way of working: the same Claude Code can be a product manager or a test engineer. Janus comes with a product development team of five and three who are always there: the Old Friend to think things through with, the Recruiter and the [Project Hub](#the-project-hub). For any other field, talk to the Recruiter, who designs a team for you. When you have too many people, it can also suggest whom to merge or archive, and nothing happens until you agree.

Save a team that works well as a **team preset** and use it in any project. If you'd rather not create digital employees, agents can join a team directly, with a line on what each is there to do. Skills and MCP servers go into the Library, shared by everyone.

## The Project Hub

**However much there is to do, you talk to one person.**

Besides the export, ledger has three more things to get done this week: page 2 of the invoice list repeats rows from page 1, customer search should forgive a typo or two, and invoices need to support more than one currency for the overseas customers starting in January. You don't have to parcel them out. Click the + next to the project, choose the Project Hub at the top, and say all of it.

The hub reads the code, then gives the paging to Claude Code and the search to Codex. Currencies touch the data, the API and the tax totals together, so that one goes to a team as a whole. All three start at once, and you can go on talking to the hub about something else. When the first is done, the hub pages through 500 invoices from a single day to see that each shows up exactly once, and only then merges the fix and tells you.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-hub-en-dark.png">
    <img src="docs/assets/screenshots/project-hub-en-light.png" width="880" alt="A chat with the Project Hub in Janus: three things asked for at once have become three cards; Claude Code's paging fix is merged, while Codex on customer search and the team on currencies are still working; below is what the hub found when checking the fix. Claude Code's work is open on the right, with what it was asked, its reply and the two files it changed">
  </picture>
</p>
<p align="center"><sub>Three things: two in progress, one merged. On the right, how Claude Code did its part and what it changed.</sub></p>

- **The hub checks the work for you.** "Done" isn't taken at its word. The hub looks at the changes, runs the checks, and sends back whatever is wrong, saying what is wrong with it. What holds up is merged into your branch, and you hear the outcome in the same chat. A team's work still goes through its own critique first.
- **You're asked only what the hub can't settle.** When a decision is yours, the hub asks and says what it would do: "Should the exchange rate be the one on the invoice date or the payment date? I'd go with the invoice date." A team's questions, and commands an agent needs approval for, also go to the hub first. What the hub leaves undecided comes to you, to settle right in this chat.
- **You can step in at any time.** Open any piece of work next to the chat and watch, or stop it if you've changed your mind. Say something in it and it's yours: the hub leaves it alone unless you hand it back.
- **You can be away from your desk.** Mention something in a project to the Steward, and it goes to the hub there. When the hub can't settle something and needs your answer or approval, that comes to the WeChat, Feishu (Lark) or Telegram account connected to the Steward, and a short reply is all it takes.

## The Steward

**First it gets to know you. Then it gets things done for you.**

The Steward is your personal agent. Switch coding agents, and you have to explain all over again how you like things done. The Steward stays, and remembers it for you. Tell Codex once to keep commit messages to one line from now on, and the next time Claude Code starts, it already knows.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-wiki-en-dark.png">
    <img src="docs/assets/screenshots/steward-wiki-en-light.png" width="880" alt="The Steward's wiki in Janus, open at the page called Me. Ways of working says the answer first, then the reasons; a test that shows the bug, before the fix; ask when unsure instead of guessing. Preferences says the standard library before a new dependency; text in an app is one short sentence; commit messages are one line. Each item ends with the number of its source, and the last one's is open: “From now on, keep commit messages to one line”, said in a session with Codex">
  </picture>
</p>
<p align="center"><sub>The Me page of the wiki. Click a number to see what you said, in your own words.</sub></p>

**How it gets to know you**

- **From your sessions with agents, it learns how you work.** What you ask for and what you correct are distilled into principles.
- **From your day, it learns what you're busy with.** Mail, Calendar, Reminders, Notes, GitHub, Notion: it reads the ones you choose, and learns what's on your plate, who you deal with and what you've promised.
- **What it learns is yours to keep.** All of it is written as pages of Markdown, each entry with its source. You can edit it, undo it, open it in Obsidian, or sync it to a Git repository of your own. Change agents or models, and it's still there.
- **Every agent starts out knowing how you like things done.** That goes for chats, teams and Loops alike, so you don't have to ask for the same thing twice. Only your preferences and ways of working go along. Your mail and calendar don't.
- **It keeps track of what you promised.** It reminds you when something is due. When it sees that a thing is done, it closes the follow-up itself and says how it knows. Every morning, you get a brief.

**How it gets things done for you**

The invoice export could just as well have started as small talk. You say "the customer is waiting for the export, and I promised it by Friday", and the Steward notes a follow-up. Click Dispatch, and the hub of the ledger project takes it from there. The outcome comes back to your conversation with the Steward.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-en-dark.png">
    <img src="docs/assets/screenshots/steward-en-light.png" width="880" alt="The Steward in Janus: the conversation is in the middle, and under each reply are the follow-ups it noted or closed and its changes to the wiki, all of which can be undone; at the end is a draft for the hub of the handbook project, waiting for your go; the panel on the right has Today, Follow-ups, Briefs, Wiki, Sources and Activity">
  </picture>
</p>

- **You can run things away from your desk.** Mention it on WeChat, Feishu (Lark) or Telegram and the Steward writes a draft; reply "dispatch 1" and the work starts. Questions and results come to your phone too. Send it a file to read or to hand on with the work, or ask for one on your computer and it sends it to you there. On Feishu and Telegram, dispatching, approving and choosing take one tap on a button.
- **It watches over every project.** Ask "how are things?" and it tells you where everything stands. It can also pass on a message, stop a task or retry one. When you name an agent or a team, the work goes straight to them; when you don't, the [Project Hub](#the-project-hub) sorts out who does it.
- **Ask once, and it keeps writing.** Say "every Friday, draft my weekly report" or "when an issue mentions signing in, draft a reply", and once you agree, that holds from then on. It only writes drafts and never sends them. You find them listed with your daily brief.
- **It can do things itself.** It follows Skills and runs terminal commands, with every step on record.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/wechat-en-dark.png">
    <img src="docs/assets/channels/wechat-en-light.png" width="264" alt="A WeChat conversation with the Steward, Janus: you ask it to fix Log In doing nothing on phones, it writes a draft, and after you reply dispatch 1 the draft goes to the hub of the storefront project; within the hour the hub reports back: fixed and merged; you ask about the other projects, and it says how ledger and handbook stand">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/feishu-en-dark.png">
    <img src="docs/assets/channels/feishu-en-light.png" width="264" alt="Two cards from the Steward, Janus, in Feishu: the team asked whether to keep the export cap, and your answer, Keep the cap, has taken the place of the buttons; Codex wants to run pip install httpx and waits for you to tap Allow Once or Deny">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/telegram-en-dark.png">
    <img src="docs/assets/channels/telegram-en-light.png" width="264" alt="A Telegram conversation with the Steward, Janus: you ask for the quote on your desktop and it sends the PDF; you send a Word file of customer notes and ask for the pricing page to be changed to match; it reads them and writes a draft, with two buttons below: Dispatch draft 2 and Drop draft 2">
  </picture>
</p>
<p align="center"><sub>In all three you can hand out work, make the call and send files both ways; Feishu (Lark) and Telegram have buttons to tap as well (illustrations).</sub></p>

Before you use it, give it a model API of your own. You choose what it reads: folders, your sessions with agents, system notifications, Calendar, Reminders, Notes, GitHub, Gmail, Notion, or your own MCP servers (system notifications, Calendar, Reminders and Notes on a Mac only). Apps and accounts are read-only to it, and it never reads your contacts, text messages or photos. Tasks and chats in Janus need no choosing: it can read them when you ask about them, and when it writes your daily brief. It starts only after you agree, and you can withdraw at any time or delete all of its data. [Where all this is sent](#is-it-safe-where-does-my-data-go).

## FAQ

### How is this different from using Claude Code or Codex directly?

With one agent, it isn't. Janus only replaces the terminal, and for small things that's all you need. The difference shows when one isn't enough. An agent asked to check its own work mostly confirms it. Someone else, ideally on another model, is more likely to see what it missed.

The way you work today isn't affected. Each agent has its own configuration directory under `~/.janus`, and Janus never writes to your own, such as `~/.codex` or `~/.claude`. `~` is your home folder: `C:\Users\<name>` on Windows.

### Which agents are supported, and will they stop to ask me?

| Agent | What it can do | Sign-in | Default permission mode |
| --- | --- | --- | --- |
| Codex | Work alone, lead, collaborate | Copy local settings, ChatGPT sign-in or a custom API | Full access |
| Claude Code | Work alone, lead, collaborate | Copy local settings, a Claude account sign-in, a Claude subscription token or a custom API | Bypass permissions |
| OpenCode | Work alone, collaborate | Copy local settings (without the `opencode auth login` sign-in) or a custom API | build (allows all tools) |
| Grok | Work alone, collaborate (not on Windows yet) | Copy local settings (with the `grok login` sign-in), a Grok account sign-in or an xAI API key | Always-approve |
| Antigravity | Work alone, collaborate | The Google account Antigravity is signed in to on this computer (sign in or switch from the app), or a Gemini API key | Skip permissions |
| Pi | Work alone, collaborate | Copy local settings or a custom API | No permission modes; acts without asking |

Permissions are each agent's own modes; Janus adds no switches on top. **With these defaults, agents will hardly ever stop to ask before they change files, run commands or use the network.** To be asked first, switch Codex, Claude Code, Antigravity or Grok to a stricter mode.

You don't have to install the agents' programs. Janus downloads each one the first time it's needed, verifies its checksum, and keeps it in `~/.janus`.

### How does the Windows version differ from the Mac version?

It works the same way, with Windows' own controls; when you close the window, it stays in the taskbar's notification area and tasks go on. It needs Windows 11, and a few things are missing:

- Grok isn't available.
- The Steward can't read system notifications, Calendar, Reminders or Notes, which come from Apple's apps.
- Artifacts can be viewed only on this computer, not from other devices.
- Projects inside WSL aren't supported.

### Will it change my code?

Yes, and where you can see it.

- **One agent**: when nothing in the folder is uncommitted and nothing else is working there, it changes the folder directly, just as it would in your terminal, and commits when you say so. Otherwise it works in a copy (a worktree). What you haven't committed is brought in as a commit of its own, and your folder stays as it is. Above the box you type in it says how many files aren't on your branch yet, and they're merged only when you say so. A folder that isn't a Git repository has no copy and is changed directly.
- **A team, in a Git repository**: when nothing in the folder is uncommitted and nothing else is working there, it changes the folder itself, and on delivery Janus commits everything not yet committed there, including edits you made along the way. Otherwise it works in a copy, merged on delivery into the branch it started from. You're told which one and why before it starts. The result may reach your branch before you've looked at it. If you don't like it, ask for changes or `git revert` it yourself; you can also choose beforehand to have it put on a new branch. A result with something unresolved, including fixes nobody has confirmed yet, is committed or merged only when you say so. Your branch is never left half merged, your uncommitted changes aren't lost, and Janus never pushes on its own.
- **The Project Hub, in a Git repository**: everything handed out is done in a copy, by default without what you haven't committed. When one agent did the work, the hub checks it and merges it straight into your local branch without asking you again, and so does a Loop with what it handed out; a team's work is delivered just as above when it works in a copy. In a folder that isn't a Git repository, the folder is changed directly, one piece of work at a time.
- **A team, in a folder that isn't a Git repository**: there is no copy. The folder is changed directly, with no diff to look at and no way back through Git. If you want isolation, run `git init` and make a commit first.

### Is it safe? Where does my data go?

Janus is a tool for one person on one machine. Its service answers only the app on this computer; web pages and other devices can't get in. The one exception is Artifact pages in the Mac version, which other devices can view with a link (see below). Before you use it on a real project, know where the limits are:

- **There is no OS-level sandbox.** Agents can read and write everything in your home folder, and `gh` and SSH work as usual. When an agent runs a command such as `aws` or `kubectl`, it uses your own sign-in. Settings › Permissions has a list of paths not shared with agents. By default it holds only the agents' own configuration and Skill directories; cloud credentials, browser data and the like are not on it, so add them if you want them kept out. Even then, an agent can still read anything on the list by using its full path.
- **The Project Hub and Loops decide things for you.** When an agent they handed work to needs a command approved, they decide first, and only what they leave undecided comes to you. They also merge changes they have checked into your local branch. Web pages and issues they read may contain misleading text, and Janus doesn't stop that. To approve every command yourself, open a chat and do the work there, without them.
- **Codex can operate your apps.** It can see windows, click and type, on a Mac once you allow it in macOS, and what is on the screen is sent to the model. In the default Full access mode, it doesn't ask before each action.
- **Artifact pages run scripts.** They run in the browser's sandbox and can't reach Janus's credentials, but they can use the network.
- **Anyone with its link can view an Artifact (Mac version only).** Devices on your local network or Tailscale can open the link without signing in; they can only look, not comment. On a local network the traffic is unencrypted, so others on it may be able to see the page. It is always on and can't be turned off in the app. To keep other devices from connecting, turn on the macOS firewall and, in System Settings > Network > Firewall > Options, set janus-server (in Janus.app, Contents/MacOS) to block incoming connections.
- **The Steward sends data out.** What it reads goes to the model API you set up, and is stored unencrypted on this computer, any keys in agent sessions included. When you ask about a project, a task or a chat, and when it writes your daily brief, what it reads in your tasks and chats is sent too, agents' answers and tool records included, with any keys in it unmasked, whether or not you added Agent sessions as a source. Your preferences and the goals it dispatches go to the models of the agents doing the work. Once WeChat, Feishu (Lark) or Telegram is connected, what the two of you say and the files you send each other pass through its servers; chats with a Telegram bot are not end-to-end encrypted, and a company's administrators may be able to read what is said on its Feishu accounts.
- **The Steward's commands run directly.** It runs terminal commands and calls MCP tools as you, without asking first, and they can't be undone.

The full lists are in [security boundaries](docs/operations/20261031-security.md) and [the Steward's security boundaries](docs/operations/20261206-security_steward.md) (both in Chinese).

### What does it cost? Are there limits?

Janus is free. Model usage goes through your own agent accounts or APIs. A team uses more than a single agent does, and the critique counts too. There is no time or token budget; you can see how many tokens each piece of work used and roughly what it cost. By default, up to 8 tasks run at once with up to 12 agent processes open, and the rest wait in line.

### What if something goes wrong?

An error tells you what happened and what to do next. If it wasn't your doing, click Report This Problem: a filled-in GitHub issue opens in your browser with the version and the relevant logs, with secrets and your home folder already taken out. The issue is public, so read it before you submit it.

### How does it work inside?

<p align="center">
  <img src="docs/assets/architecture/architecture-en.png" width="880" alt="Architecture of Janus. The upper half is the control lane: the macOS and Windows apps and the janus command reach the Rust orchestrator over REST requests and an SSE event stream; the orchestrator starts six kinds of coding agents in separate child processes through its ACP engine, and the agents hand back structured receipts through Janus's MCP tools. The lower half has three tracks: projects (chats with one person, team tasks, worktree delivery, Loops, Project Memory), the Steward (sources, personal wiki, briefs and follow-ups) and the ledger of facts (events are written to SQLite first, then turned into views and the inbox)">
</p>

- **One orchestrator for every agent.** Written in Rust, it starts each agent in a separate child process over ACP (Agent Client Protocol). The Mac and Windows apps are both native, and only display.
- **Work is handed in through tools, not parsed out of replies.** Assigning work, handing in results and reporting problems all go through MCP tools, so Janus gets structured records it can check and send back.
- **Every step is recorded as an event first.** All data is in `~/.janus`. A task can be replayed to any step, and work picks up again after the service restarts.

### How does Janus keep its own quality up?

Coding agents write the code following [AGENTS.md](AGENTS.md) and go through its checks one by one before merging. Its rules come from things that really went wrong, such as a task deleting files in the repository. As of December 28, 2026, [LESSONS.md](LESSONS.md) holds more than 70 of these lessons, and the major trade-offs are written down in the [decision records](docs/decisions/index.md). Large changes and releases go through `just e2e`, which does what a user would do in a real build of the app and checks what the pages say.

### Why the name?

Janus is the Roman god of gates, with one face turned to what is yet to be made and the other to what is done. It also stands for Joint Adversarial Network for Unified Software: what one agent makes has to stand up to another before it reaches you.

### How do I build it from source?

This is for a Mac. Building and packaging the Windows app is covered in [checks and packaging on Windows](docs/operations/20261227-windows.md) (in Chinese).

You need the Rust toolchain (edition 2024), Swift 6 (Xcode or the command line tools), [just](https://github.com/casey/just), and Node.js 22.19 or later with the npm that comes with it.

```sh
just install   # build the service and install it to ~/.janus/bin/janus
just start     # run it as a service that starts at login; or use just run to run it in the foreground
just mac       # run the app from source, connected to that service
```

`just` with no arguments lists every command. Packaging and deployment are covered in [deployment](docs/operations/20261031-deployment.md) (in Chinese).

## Documentation and license

The engineering documentation is written in Chinese and starts at [docs/index.md](docs/index.md). The [glossary](docs/domains/20261213-glossary.md) explains the names, and the [changelog](CHANGELOG.md) covers every version. The screenshots and the animation on this page show demonstration data in the real app.

Janus is released under the [MIT License](LICENSE).
