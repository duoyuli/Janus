<div align="center">

<img src="docs/assets/icon.png" width="112" alt="The Janus app icon: a gate with two faces">

# Janus

**One person, a team of agents.**

The models are smart enough. What is missing is the organization.<br>
Janus turns the coding agents you already use into a team that divides the work, checks each other and delivers results that pass acceptance; you step in only when a decision is yours.

<sub>Creation challenged, Perfection forged.</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
[![CI](https://github.com/duoyuli/Janus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/duoyuli/Janus/actions/workflows/ci.yml)
![macOS 15 or later on Apple silicon](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)

[English](README.md) · [中文](README.zh-CN.md)

**[Download for macOS](https://github.com/duoyuli/Janus/releases/latest)** · [Website](https://janus.liduoyu.site/) · [Why Janus](#why-janus) · [Three ways to work](#three-ways-to-work) · [Get started](#get-started) · [Chat](#chat) · [Teams](#teams) · [Steward](#the-steward) · [FAQ](#faq) · [Documentation](#documentation) · [Changelog](CHANGELOG.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo/demo-en-dark.gif">
    <img src="docs/assets/demo/demo-en-light.gif" width="880" alt="An animated demo of Janus in eight steps: a goal written on a team's home page and handed to the lead; the lead splits it into four subtasks with acceptance criteria; two digital employees work with their plans, thinking and edits in view; a third verifies independently; the lead asks you one question and you pick an option on the run page; the delivery card shows the evidence for every criterion; the inbox gathers what every team needs from you; the Steward notes as follow-ups what you promised in Claude Code">
  </picture>
</p>
<p align="center"><sub>One run from start to finish: you write the goal and answer one question; the team does the rest and delivers with evidence for every criterion.</sub></p>

## Why Janus

Janus is a native macOS app. It turns six coding agents you already use (Codex, Claude Code, OpenCode, Grok, Antigravity and Pi) into one team: a lead agent breaks the goal down, hands out subtasks and arranges independent verification, every acceptance criterion is answered with evidence, and what reaches you is a result that holds up. It also comes with a steward that works for you alone, remembers what you are working on and what you promised, and passes the work to the right team. Everything runs on your Mac, with no account.

### The problem is the organization, not the model

One coding agent is a tool. Run four at once and you become their manager: you carry one agent's output to another for review, decide who fixes what the reviewer found, restart the one that stalled, and keep two of them from editing the same file.

Agents have no ego. They don't fight for credit or defend a bad call, and they drop a plan the moment it stops working. But they have failings of their own: they tell you what you want to hear, grade their own work generously, say "done" before they are, and forget what you asked for once the session changes. Human organizations built their processes to keep egos in check. A team of agents needs a different set.

### An organization that doesn't run on trust

| What goes wrong in a team of agents | What Janus does |
| --- | --- |
| No one owns the result, so everyone works alone | A lead agent owns the goal: it breaks it down, delegates, sends work back, reassigns it and delivers |
| "Done" means the agent said so | Every subtask carries acceptance criteria answered one by one with evidence; miss one and it goes back |
| Checking your own work only confirms it | Another employee verifies independently, on another model if you like: Claude Code leads, Codex writes, Grok checks |
| Two agents edit the same file | Subtasks that may run at once cannot own the same files, and an edit outside one's own is reported at once |
| Starting over damages your code | Each run works in its own worktree and merges back only on delivery, or after you accept when work was left unfinished; every step is an event you can replay |
| Everything is asked of you, or nothing is | Trade-offs stay with the lead; only approvals, questions only you can answer and deliveries to accept reach your inbox |
| No memory | The steward remembers who you are, what you want and what you promised, and what you asked for once goes into every chat and team run |

### Janus is built the same way

Six weeks from the first line of code: more than 1,500 commits and more than 200 stable releases. Every change to the repository is written, reviewed and merged by coding agents, while people set the goals and make the decisions. How quality is kept is in the [FAQ](#faq).

## Three ways to work

From hands-on, to handing over a goal, to mentioning it once: Janus offers three ways to work with agents, depending on how much you want to let go.

**[Chat](#chat) · You and one agent, hands on**<br>
Pick a folder and an agent and start. Every agent keeps its native capabilities and permissions; Janus only replaces the terminal, laying out the plan, the thinking, each tool call and the context used, and taking pasted screenshots.

**[Teams](#teams) · You set the goal, a team of agents delivers**<br>
These agents serve as digital employees, each with its own duties, and form a team that moves into one project folder. The lead agent breaks the goal down, hands out subtasks and arranges independent verification, and every acceptance criterion has to be answered with evidence. You stop watching four terminals and step in only when a decision is yours.

**[Steward](#the-steward) · Mention it once; it remembers and hands it out**<br>
A personal steward that works for you alone. It learns what you are working on and what you care about from the sources you add: folders, what you said in Claude Code, Codex, Pi and Janus, system notifications, Calendar, Reminders and Notes, and the GitHub, Gmail and Notion accounts you connect. What it reads becomes a personal wiki you can edit at any time, and what you promised becomes follow-ups it reminds you of when they come due. When it sees something should go to one of your teams, or that one agent can finish it, it drafts the goal, and one click sends it to the team or starts a chat. It is also the only agent you can talk to in WeChat.

Whatever the three hand back that you need to look at, click or fill in can come as a web page: an agent publishes an [artifact](#artifacts), Janus opens it in your browser, and you annotate the page and send it all back at once.

```mermaid
flowchart LR
    you(["You"]) -->|"folder and agent"| chat["Chat<br>one agent"]
    you -->|goal| team["Team<br>lead and collaborators"]
    you <-->|"Mac or WeChat"| steward["Steward"]
    sources[("Folders<br>agent sessions<br>notifications and calendar<br>accounts")] -.->|reads| steward
    chat -.->|"what you said"| steward
    team -.->|"what you said"| steward
    steward -->|"drafts a goal, you send it"| team
    steward -->|"drafts a goal, you send it"| chat
```

## Get started

Janus needs an Apple silicon Mac on macOS 15 or later. The app bundles the Janus service and Node.js. The first time you use an agent, Janus downloads its program and checks it before installing, so there is no CLI to install and no official install script runs.

1. **Download and install** `Janus-<version>.dmg` from [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) and drag Janus into Applications. The package is not signed with an Apple certificate, so on first launch macOS may say the developer cannot be verified: open System Settings › Privacy & Security and choose Open Anyway. The guide is one page: send the line it gives to Claude Code or Codex on your Mac, and it sets Janus up for you. You can switch between Chinese and English right in the guide, and see it again under Settings › About › Guide. Watch the Demo at the top of the guide walks you through two minutes of demo data, from the steward to a team to your Inbox, with no model and no tokens spent; see it again any time under Help › Watch the Demo. You can also follow the steps below yourself.
2. **Connect an agent** under Settings › Agents and run the configuration check. Choose **Copy Local Settings** to reuse the model settings and sign-in already on this Mac, or sign in again, enter an API key, or use a custom API.

That is all a **chat** needs: click + beside Chat in the sidebar (⌥⌘N), pick an agent and a project folder, and start talking.

3. **Bind employees to the agent** under Settings › Employees: choose the agent, model and permission mode, and turn on **Can Be Lead** for the ones that should lead. A default team of five is ready to go; for another trade, chat with the Recruiter and let it design a group for you.
4. **Form a team**: click + beside Team in the sidebar, pick a folder, choose the employees and the lead agent.
5. **Hand over a goal**: write it on the team's home page and choose **Send to Lead**.

To turn on the **Steward**, click it in the sidebar, set up the model endpoint it uses, agree, and pick the sources it may read.

**Or let an agent set it up for you.** Steps 2 and 3 and the Steward's model can be left to Claude Code or Codex in your terminal: choose **Set Up with an Agent** (on the Get Started bar and under Settings › Agents) and send it what is copied. It runs the `janus` command that comes with Janus to see what is set, proposes a plan, and once you confirm it connects the agents, binds the employees and sets the Steward's model. Credentials reach the command only through the clipboard or an environment variable, never in a command line or its output.

No project at hand? Copy the bundled example out of the repository and use the copy:

```sh
cp -R examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

Permissions, updates and the example are covered in [Installation notes](#installation-notes), and building from source in the [FAQ](#faq).

## Chat

**You and one agent, hands on.**

Work one-on-one with an agent (Codex, Claude Code, OpenCode, Grok, Antigravity, Pi) or a digital employee. Pick a project folder and it reads code, edits files and runs commands there under its own permission mode, exactly as it would in your terminal. Janus only changes the window: the plan, the thinking, each tool call (how long it took, its exit code, the files it touched) and how much of the context is used are all laid out for you, and screenshots paste straight in; switch the model, reasoning effort and permission mode right under the composer, and the efforts offered are the ones the chosen model supports.

No project needed: without one it works in a fresh directory that is cleared away with the chat. With one it edits that folder directly, and deleting the chat leaves the folder alone. A chat stands apart from teams, with no lead agent and no acceptance. A report, chart or prototype for you to look over, it can publish as an [artifact](#artifacts) that opens in your browser.

## Teams

**You set the goal, a team of agents delivers.**

A team is made of digital employees. Each is bound to an agent and carries preset instructions (its duty and how it works), a model and a permission mode, and different agents can mix in one team: Claude Code leading, say, Codex writing the code and Grok verifying it. A team moves into one folder: each item under Team in the sidebar is a folder plus a group of digital employees.

You hand the goal to the lead agent. It does the work itself or splits it among the other employees, checks what comes back, and delivers to you. No more watching four terminals at once:

- **A lead agent owns the goal.** It decides what to do itself and what to delegate, sends back what falls short, reassigns what does not fit, and delivers.
- **[Checked before it lands.](#checked-before-it-lands)** Every subtask carries acceptance criteria and comes back with evidence for each. Another employee can verify the diff independently, and Janus adds what it found itself.
- **[One inbox for the calls that are yours.](#only-your-decisions-reach-you)** Approvals, questions only you can answer and deliveries to accept, from every team. Technical trade-offs stay with the lead agent.
- **[Loops: teams that wake on their own.](#from-a-run-to-a-loop)** The lead agent wakes on a schedule, looks around, dispatches what needs changing as runs, and asks you only what you must decide.
- **[Away from your desk? Decide from your phone.](#decide-from-your-phone)** Pair a phone with a QR code, then approve commands and answer questions over your local network or Tailscale, so no run waits for you to get back.

### How it works

```mermaid
flowchart LR
    you(["You"]) -->|goal| lead["Lead agent"]
    lead -->|"subtasks with acceptance criteria"| board[("Shared board")]
    board --> a["Collaborator agent"]
    board --> b["Collaborator agent"]
    board --> v["Independent verification"]
    a -->|"result with evidence"| lead
    b -->|"result with evidence"| lead
    v -->|verdict| lead
    lead -->|delivery| inbox[["Your inbox"]]
    lead -.->|"decisions only you can make"| inbox
    inbox -->|"accept, or ask for changes"| lead
```

1. **You set a goal** on the team's home page.
2. **The lead agent drives the goal** with `/goal`. A small goal it finishes in its own session. A larger one it breaks into subtasks, each with an assignee, dependencies and acceptance criteria, and Janus validates them before any work starts.
3. **Collaborator agents take the subtasks**, each in a session of its own. Progress and questions go on the shared board. Collaborators never message each other; everything goes through the lead agent. Once it has delegated, the lead agent only coordinates: it sends work back, reassigns it, or checks the results, and never takes the work over.
4. **The lead agent delivers.** You accept the result, or ask for changes and get a new delivery.

### Checked before it lands

Every subtask carries acceptance criteria. The agent that did it answers each one with evidence and says where the evidence comes from: a test it ran, a command it ran, code it read, or reasoning alone. Miss one, and Janus sends the result back. The lead agent can also arrange an independent verification: another employee is given the diff and returns a verdict.

The delivery card gets straight to the point: the lead agent's conclusion first, then a line of counts separating what was actually run from what was only claimed, then what needs your eyes. Each item says where it comes from: a question the lead agent left for you, or something Janus found itself, such as a criterion that was not met, a subtask that changed files without independent verification, or a file the lead agent edited on its own.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-en-dark.png">
    <img src="docs/assets/screenshots/delivery-en-light.png" width="880" alt="A run delivered by a team in Janus: the sidebar is split into Steward, Team and Chat; in the middle the lead agent mentions you in the conversation to accept it, the delivery card says what changed and how each subtask's criteria were checked, and the four finished subtasks are listed beside it">
  </picture>
</p>
<p align="center"><sub>A team's delivery: three subtasks by one employee, an independent verification by another, 8 of 8 criteria met, and two things left for you to look at.</sub></p>

When the delivery is a report (research, analysis, a plan), the lead publishes it as an [artifact](#artifacts): tables, charts, how it was checked and what is left undone are all on the page. The delivery card opens with the report's title and Open, and the reply holds only a one-line conclusion and the decisions that are yours.

### Only your decisions reach you

Technical choices and trade-offs are the lead agent's call. Approvals, decisions it hands to you and deliveries waiting for acceptance all flow into one inbox, from every team. Answer choices in place, leave what nobody is waiting on for later, and ignore what you do not care about.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/inbox-en-dark.png">
    <img src="docs/assets/screenshots/inbox-en-light.png" width="880" alt="The Janus inbox with four items from three teams: two deliveries waiting for review, a command an agent asks to run, and a question from the lead agent with two answers to choose from">
  </picture>
</p>
<p align="center"><sub>The inbox: a delivery to accept, a command an agent wants to run, a question only you can answer.</sub></p>

### Watch, steer or take over

At the heart of each run is your conversation with the lead agent. Who starts what, what comes back, what gets reworked and what gets stuck appear there as they happen, and what needs you mentions you. Each collaborator's session has a tab of its own: its plan, its thinking, each tool call and how much of its context is used, all in view. Open it to watch the work, steer at any moment, or take over when you need to.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-en-dark.png">
    <img src="docs/assets/screenshots/session-en-light.png" width="880" alt="A run in Janus with the QA engineer's tab open, its session in the middle: its plan two thirds done, a test run in progress, and buttons to steer or take over; beside it, the subtask's topic with what the lead agent asked for and its acceptance criteria">
  </picture>
</p>
<p align="center"><sub>A collaborator's session, opened from its tab: an independent verification at work.</sub></p>

### From a run to a Loop

A run is one goal, from start to delivery. A Loop wakes a team's lead agent on a schedule you set, a preset or any five-field cron expression. It looks around first, answers what a sentence can answer, and dispatches what needs changing as new runs; when a run ends, it wakes again to look at the result. It asks you only what only you can decide, and everything it does lands in your inbox.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/team-en-dark.png">
    <img src="docs/assets/screenshots/team-en-light.png" width="880" alt="A team's home page in Janus: its folder and three employees, shared context and team memory, the goal box, a delivery ready to accept, two Loops on schedules, and the run history">
  </picture>
</p>
<p align="center"><sub>A team's home page: the goal box, what is pending, its Loops and the run history.</sub></p>

### Decide from your phone

Open Settings › Phone Access on the Mac, and a phone on the same local network or Tailscale network scans a QR code to pair. The Janus service serves the web version itself, so there is nothing to install on the phone. It is built for what you do away from your desk: answer the inbox with a tap, see who is on each subtask and how far along, approve commands with their diff in view, fill in the forms an agent asks for, send the lead agent a line, or start a run with one sentence. Acceptance, settings, Loops and artifacts stay on the Mac.

Every paired device is listed in the Mac's settings, and unpairing one cuts it off at once. Traffic on the local network is plain HTTP, so turn this on only on a network you trust. When away, connect back through Tailscale, and never forward the port to the Internet.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/web-en-dark.png">
    <img src="docs/assets/screenshots/web-en-light.png" width="560" alt="Janus on the web on a phone: the inbox on the left, with a delivery to accept, a command waiting for approval and a choice from the lead agent; on the right a run page where the lead agent's question and a collaborator's approval are handled in place">
  </picture>
</p>
<p align="center"><sub>The web version on a phone: answer choices from the inbox, and handle questions and approvals on the run page.</sub></p>

### More details

- **Worktrees that merge back.** On a Git repository each run starts from your `HEAD` in its own worktree, and asks first whether to bring your uncommitted changes along. Each delivery fast-forwards the branch you were on, or goes to a branch of its own if you choose; a delivery that leaves a subtask failed or a verification not passed waits for your acceptance instead. Janus never leaves a half-done merge in your checkout or loses your uncommitted changes; when something does not fit, the lead agent asks you.
- **Files have owners.** Subtasks that may run at the same time cannot own the same files, or the whole plan is rejected. An agent that edits a file another subtask owns is reported at once.
- **A team that knows your project better with every run.** Each team has shared context that every run starts from, and a team memory: memories agents keep for the runs after them, each marked with who wrote it, which files it rests on, and whether you said it, it was checked or only inferred. Every earlier version is kept, and a chat opened in the team's folder can search them too. Each memory shows how often it was found, and the ones whose files changed or that nobody uses are flagged. After a few deliveries the lead checks those first, then merges duplicates and drops what is stale; see each change and undo the whole pass. In a Git repository, a new team's first memories come from its commit history, and later passes also read commits made outside Janus.
- **Hire by talking.** Ask the Recruiter to design a group of employees for your trade in a chat, or to rework the ones you have (names, duties, groups and instructions, with the old instructions beside the new); edit what it proposes, then save. Every save keeps a version you can compare and restore, and each task records which version it used. Groups export as Markdown files.

## The Steward

**Mention it once; it remembers and hands it out.**

The Steward belongs to no team and works for you alone, and it is the only part of Janus that talks to you in WeChat. It reads the sources you add, works out your preferences and what you want done, keeps it as a wiki you can edit at any time, and notes what you promised as follow-ups. When it sees something should be done in a folder where you already set up a team, it drafts that as a goal; it goes out only when you click, or reply in WeChat.

It uses a model endpoint you configure (OpenAI Chat Completions, OpenAI Responses or Anthropic Messages format) and reads only the sources you add, in four groups:

- **This Mac**: the folders you choose for it; what you said in Claude Code, Codex, Pi and Janus, both the session records already on this computer and your chats and team runs in Janus, your own words only and never the agents' replies; and system notifications from the apps you pick.
- **Apple apps**: Calendar, Reminders and Notes, read only after you allow it in the macOS dialog, never from their databases and with no Full Disk Access.
- **Accounts**: GitHub notifications, your Gmail inbox and Notion pages you viewed lately. Tell it in a few words what to collect, and a collecting agent searches with that account's read-only tools accordingly, saying why for each thing it keeps or leaves; click "Collect these" and it remembers. Each collection calls the model, so you pick how often on the account's card (every 5 minutes to every 4 hours). Before connecting it says what it reads and who the data passes through, and lets you preview what it would collect; Gmail is opened read-only, without even marking mail read.
- **Services**: a remote MCP server of your own. By default it is looked into while answering; turn on Collect too and it is collected like an account, by what you wrote.

What it does with them:

- **One conversation that stays.** The Mac and WeChat share one conversation that is never cut off by day: it remembers what you talked about and looked up, and summarizes the older part as it grows. Add a line while it is answering and it joins the same turn.
- **A wiki of you.** What it learns about you, your projects, the people and organizations you deal with and the topics you care about is written as Markdown pages in folders by kind, each kind with a fixed set of sections, plus a journal page a day; each item says where it came from, and pages link to each other with `[[page name]]`. It organizes what came in at the interval you choose (30 minutes by default) and looks the whole wiki over each night at the hour you choose (3 AM by default), merging duplicates, fixing what went stale and adding links. The folder is both a Git repository and an Obsidian vault: edit pages in Janus or in Obsidian, see who changed what, and undo any change. It never rewrites what you wrote; when something new contradicts it, it suggests a change and waits for you. Pages you mark private it never reads.
- **Say it once, and every agent knows.** The Ways of working and Preferences on your own wiki page go to the agent at the start of every chat and every team run, so what you asked for once need not be said again in each team. Only what you said yourself goes in there, distilled into a few principles; nothing from mail or web pages does, and each session shows what it was given. Turn it off in Settings › Steward, or for one team on its page.
- **Follow-ups: promises are not forgotten.** It notes what you need to follow up (promises you made, people waiting on you, deadlines) and which team it belongs to. When later information shows one is done, no longer needed or moved, it closes or changes it itself, says why, and you can undo it. When one comes due, it reminds you in the conversation, and in WeChat when connected. Follow-ups have a page of their own: mark one done, or take it back when it is not a follow-up at all; what you settle or delete is not reminded of, brought up in a brief or noted again.
- **Briefs: one a day.** At 08:30 by default, it first sorts what came in, then writes about changed and upcoming follow-ups, what changed in the wiki and the runs it dispatched; a line in the conversation opens the full brief. Every brief is kept, so you can page back by date to see what it read, what it noted and what came of it.
- **Hands work off to a team or a chat.** Work that needs splitting up, delivering and accepting goes to a team: on the Steward's Handoffs page, give each team one of two choices, Off or Ask me; a new team starts at Ask me. Work one agent can finish goes to a chat, in a new empty folder, a project you chatted in or a team's folder, with the agent and settings of your last chat; you can change the folder and the agent on the draft. It writes what you ask as a goal, with your own words kept apart from the background it adds; it only drafts, and nothing starts until you click Send or reply "派1". Janus writes the team's questions, approval requests and deliveries into your conversation (and to WeChat when you asked there). Reply in your own words with the request's number (#1), whether you pick an option, approve a command, add a note or fill in a form, and it passes that on; a team's words never count as yours. Acceptance stays on the Mac or the phone's web page. Each time a chat finishes a turn, Janus writes back what it said last; once you speak in the chat yourself, it is yours to carry on.
- **Ask it about any team.** It sees every team's runs, Loops and what waits on you, so "how are things?" or "what needs me?" gets an answer. For a team that is not Off, it can pass on your words, answer a question or approval, stop a run, retry a failed one or wake a Loop now, even for runs it did not dispatch; it does only what you said in this message, and each step is in the activity log. A team set to Off is seen, never moved on. "Tell me about other runs too" on the Handoffs page is on by default: other runs' questions, approvals and failures are written into the conversation and sent to WeChat too.
- **Always a message away in WeChat.** Scan a QR code to connect your own WeChat ClawBot. What you write there is the same conversation as on the Mac, and the daily brief can go there too if you choose. Only the account that scanned is listened to, and confirming tidy plans and changing settings stay on the Mac.

<details>
<summary>More: a wiki that moves with you, the library, your terminal, tidying folders</summary>

- **A wiki that moves with you.** Give it a private Git repository of your own and the wiki syncs there with its whole history; on another Mac, give the same address and it comes back. When both sides changed the same lines, what you wrote always wins; when both were the steward's, it picks one of the two originals and says why.
- **Uses the library's skills and MCP servers.** The same library your team's digital employees use is there when it answers you and writes the brief: it finds the skill that fits and follows it, and calls the tools of the MCP servers. A tool runs as soon as it is called, and each call is listed under that reply and in the activity; turn it off in Settings › Steward.
- **Works in your terminal for you.** It can run commands on this Mac as you, with the environment of a new terminal of yours, so the tools installed here and their sign-ins work, and it can follow a skill that runs commands all the way through. A command runs as soon as it is called, and each is listed under that reply and in the activity; to keep it out, turn off Shell in Settings › Steward.
- **Tidies your folders.** Choose Daily or Weekly on a folder and it takes a look on that schedule and proposes a plan: installers you already used go to the Trash, screenshots go together, stray files move where they belong. The plan is grouped by kind; untick what you don't want and run the rest in one click. Each change is checked again against the folder as it is now; nothing changed in the last 7 days goes to the Trash, and nothing is overwritten. The whole plan can be undone, and what went to the Trash can be put back from the Finder.

</details>

- **Your apps and accounts are read only, and what it keeps can be undone.** It only reads your apps and accounts: tools that change things can't be turned on, and it never reads Contacts, Messages or Photos. Folders change only when you allow it and run a plan. Every wiki change, every follow-up it notes or closes and every tidied folder can be undone. Work for a team is only ever drafted; that is in the code, and no prompt can change it. With Shell on, it can do what you can in a terminal, including changing and deleting your files and sending things; what the library's MCP tools can do is up to the servers you add. With both off, it cannot send messages, delete files for good or pay for anything.

Before it collects anything, it explains that this information is sent to your model endpoint and stored unencrypted on this Mac, and starts only once you agree. You can withdraw at any time or delete all its data. To keep something from it, don't add that source, don't tick that app, or say what to leave out in an account's What to collect. Account sign-ins stay only on this Mac and are deleted when you sign out or remove the source. The Steward's API answers only the app on this Mac; paired phones cannot read it. When you connect WeChat, what you and it say there goes through WeChat's servers.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-en-dark.png">
    <img src="docs/assets/screenshots/steward-en-light.png" width="880" alt="The Janus Steward: its five pages in the toolbar (Conversation, Briefs, Follow-ups, Context, Handoffs); at the head of the conversation, how many follow-ups are open, a way to their page; below, each reply lists the follow-ups it noted or closed and the wiki changes it made, each with Undo">
  </picture>
</p>
<p align="center"><sub>The Steward: what you mention becomes a follow-up, on a page of its own, that you can send to a team in one click; under each reply, the follow-ups it noted or closed and its wiki changes, each with Undo.</sub></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/wechat/wechat-en-dark.png">
    <img src="docs/assets/wechat/wechat-en-light.png" width="300" alt="A WeChat conversation with the Steward, Janus: you ask it to fix the login page error, it drafts a goal for the storefront team and sends it after you reply 派1; you answer the team's question with #1 A; then the delivery arrives: callback URL fixed, two tests added, 3 files changed">
  </picture>
</p>
<p align="center"><sub>Passing work on from WeChat (illustration): the Steward drafts a goal, you reply “派1” to send it, answer the team's question right there, and the delivery comes back to WeChat.</sub></p>

## Artifacts

**What you need to see, click or fill in, as a web page.**

Reports, charts, clickable prototypes, comparison tables: instead of a long reply, chats, a team's lead and collaborators, and Loops can publish them as an artifact. Each version opens in your browser as soon as it is published, and the conversation keeps a card with its title and version, marked when a newer one exists.

- **Comment on the page itself.** Press Comment, then click the spot or select the text you want changed and write right there; the page shows a number for each. Comments and overall notes wait under To send, through reloads and closed tabs, and Send to Agent sends them all at once. The agent's message says where on the page each comment sits, and it makes the changes and publishes the next version.
- **Forms for what you need to fill in.** What needs your decision or your details, the agent can put in a form on the page; it goes back with your comments. The page also remembers your ticks and counts, across versions.
- **Big reports go out whole.** A page or chart a script made in the working directory is published straight from the file, so a report of a megabyte or more is not cut down to fit the agent's reply. Only plain files inside the working directory are read, never hidden ones like `.env`.
- **Every version is kept.** Edits send only what changed; when two agents edit the same page, the later one reads the newest version first, so neither overwrites the other. Artifacts are deleted with their chat or run.
- **Opens only on this Mac.** Each version has its own address that only a browser on this Mac can open; the page can't reach Janus's credentials or use your browser to call Janus as you. Artifacts don't show on the phone's web page.

## Supported agents

Janus talks to agents over ACP (Agent Client Protocol). Each agent gets its own configuration directory under `~/.janus`, so your own setup is never touched. A digital employee's skills, MCP servers and instructions reach the agent when its session starts, never through its configuration files.

| Agent | In a team | Sign-in | With no permission mode set |
| --- | --- | --- | --- |
| Codex | Lead or collaborator | Copy Local Settings, ChatGPT sign-in, or a custom API | Full access |
| Claude Code | Lead or collaborator | Copy Local Settings, a Claude subscription token, or a custom API | Bypass permissions |
| OpenCode | Lead or collaborator | Copy Local Settings, or a custom API | build (every tool allowed by default) |
| Grok | Lead or collaborator | Copy Local Settings (including custom models and `grok login`), or an xAI API key | Grok has no permission modes; tools run without asking |
| Antigravity | Collaborator and chat (its `/goal` reports no progress) | The Google account `agy` signed in with on this Mac, or a Gemini API key | Auto |
| Pi | Collaborator and chat (it has no `/goal`) | Copy Local Settings, or API keys | Pi has no permission modes |

With these defaults a goal runs without stopping for approvals. To be asked first, give that employee a stricter mode.

## Installation notes

- **macOS versions.** Janus supports the three latest major versions of macOS (15, 26 and 27).
- **Permissions.** On first launch Janus shows a checklist for Full Disk Access, App Management and Screen Recording. One button walks through them in order; you still switch each one on in macOS. It is also under Settings › Permissions. See [macOS permissions](docs/architecture/20261031-frontend.md#macos_permissions).
- **Updates.** Later releases install from Settings › About › Updates, downloading only the changed parts, and the app restarts into the new version. The app follows stable releases by default. To try features still in testing, set the update channel to Release candidates (RC).
- **Language and input.** Press ⌘, and choose Follow System, 简体中文 or English under General › Language. The composer sends with ↩ and adds a line with ⇧↩; to send with ⌘↩ instead, change General › Send Messages.
- **Claude through an API.** Select **Custom API** under authentication, then click **Insert Template** or paste your `export KEY=value` lines for the endpoint, token and models.
- **An existing service.** The app ships with its own Janus service. If you already run one with `just start`, the app connects to it. See [Deployment](docs/operations/20261031-deployment.md#macos_app).
- **The example.** `examples/calc/` must be copied outside the repository before a team or chat uses it. As a Git repository with one commit, each run works in its own worktree and keeps a diff. Without Git, agents edit the directory in place; if another run is already working there, Janus warns you but does not stop you. Verify the result with `python3 -m unittest discover -s ~/calc`.

## FAQ

### How is this different from using Claude Code or Codex directly?

In a chat, it isn't: the same agent with the same capabilities and permission modes, with Janus replacing only the terminal and laying out the plan, the thinking, each tool call and the context used. The difference is in teams and the steward: one goal is shared out among a group of agents that check each other, and the steward ties together what you said and promised everywhere.

The way you use your agents now stays as it is. Janus never writes the agents' own settings (`~/.codex`, `~/.claude`, `~/.grok` and the like); each agent gets its own configuration directory under `~/.janus`. Each keeps its own permission modes, and Janus adds no second switchboard.

### Isn't one agent enough? Why a team?

For a small goal one is enough, and the lead agent finishes it in its own session. As goals grow, the hard part is not ability but checking. An agent checking its own output mostly confirms it; another employee, ideally on another model, going over the diff sees what the first one missed.

Agents have no ego: point out a problem and they fix it, with no face to save. Someone just has to point it out, and the team is that someone.

### Can I trust the results?

Janus does not take an agent's word for its own work. Every acceptance criterion is answered with where the evidence comes from: a test it ran, a command it ran, code it read, or reasoning alone. The delivery card separates in one line of counts what was actually run from what was only claimed, then lists what Janus found itself: criteria not met, subtasks that changed files without independent verification, files the lead agent edited on its own. Whether to accept is your call.

### Will it change my code?

Yes, that is how it works, but in the open. On a Git repository a team's run starts from your `HEAD` in its own worktree and merges back into the branch you were on at delivery (after you accept, when it left work unfinished), never leaving a half-done merge or losing your uncommitted changes. Without Git, the run edits the directory in place and no diff is kept. A chat with a project edits that folder directly.

The agents' programs live in `~/.janus`: each download is checked against what its publisher gives and not installed if it fails, and no install script that edits your shell profile runs.

### Is it safe? Where does my data go?

Janus is built for one machine and one person. Know these boundaries before pointing it at a real project:

- **No OS-level sandbox.** Agents see a mirror of your home directory, so `gh`, SSH and your other tools keep working. They can read and write everything in it except the paths you hide. By default those are other agents' configuration and high-risk credentials.
- **The service is local.** It lets in only the Janus app on this Mac and the phones and browsers you paired from it, over plain HTTP on the local network.
- **Artifact pages run scripts.** Pages run in the browser's sandbox and can't reach Janus's credentials, but they may load outside resources and reach the network, the same kind of risk as an agent that can go online.
- **The Steward sends data out.** What you point it at goes to the model endpoint you configure; the goals it passes to a team (your words and the background it adds) go to the team's agents' models; when it looks into an MCP server of your own, the query goes to that server.

The full list is in [security boundaries](docs/operations/20261031-security.md).

### What does it cost? Are there usage limits?

Janus is open source under the MIT License and free. Model costs go through your own agent accounts or APIs.

There is no time or token budget. Tokens, cost and context are in plain view for every run and subtask, and never capped. The only limit is the machine: by default up to 8 runs work at once and up to 12 agent processes stay open, and the rest wait in a queue.

### What if something goes wrong?

Every error says what happened and what to do next, with a button that takes you there (Go to Settings › Agents, Retry); common ones, such as an agent signed out or out of quota, a network or proxy in the way, or a rejected Git push, come with the fix. When it isn't your doing, Report This Problem opens a GitHub issue filled in with the problem, the version and the logs that go with it, keys and your home folder taken out, for you to read and submit.

### How is it built?

<p align="center">
  <img src="docs/assets/architecture/architecture-en.png" width="880" alt="Janus technical architecture. Top, the control lane: the Mac app, the phone web page and the janus command reach the Rust orchestrator over REST and an SSE event stream; the orchestrator starts six coding agents (Codex, Claude Code, Pi, OpenCode, Antigravity, Grok) through the ACP engine, each in its own process, and they hand structured receipts back through the board MCP. Bottom, three tracks: Teams (lead, board, workers, worktree delivery, Loops, team memory), the Steward (sources, a pi SDK sidecar, a personal wiki, briefs and follow-ups, the shared About you) and the event ledger (events written to SQLite first, then views and the inbox, with 103 data versions migrated step by step)">
</p>
<p align="center"><sub>The whole picture: one Rust orchestrator and one session layer behind Chat, Teams and the Steward, with every step recorded as an event first.</sub></p>

- **One orchestrator for every agent.** A Rust orchestrator starts each agent in its own process over ACP (Agent Client Protocol). The Mac app, the phone's web page and the `janus` command talk to it over REST and an event stream.
- **Structured hand-backs through tools, not parsed replies.** Delegating, handing in results and answering acceptance criteria all go through the board's MCP tools, so Janus gets structured records to check and send back.
- **Local-first, replayable end to end.** One Mac, no account. Data lives in `~/.janus`, and every step is recorded as an event first: a run replays to any event, and work continues after a restart.
- **One library for skills and MCP servers.** Kept once and shared by every employee, through a single skill and a single MCP server per session. No agent configuration file is written. Type `/janus:skills` or `/janus:mcp` in a session to see what it got.

### How does Janus keep its own quality?

Janus is developed by agents. Its own changes are written, reviewed and merged by coding agents working under [AGENTS.md](AGENTS.md). Each rule in its pre-merge checklist comes from something that went wrong: a run once deleted files inside the repository, and a collaborator agent once impersonated the lead agent on the board. More than 60 such lessons are recorded in [LESSONS.md](LESSONS.md), and more than 120 decisions in [docs/decisions](docs/decisions/index.md). Six weeks from the first line of code: more than 1,500 commits and more than 200 stable releases. Every change ends with `just e2e`, which runs every user journey on a real build of the service and the app and checks what each page shows against the service's own records.

### Why the name?

Janus is the Roman god of gates, with one face turned toward what is being created and one toward what has been done. It is also an acronym, Joint Adversarial Network for Unified Software, and that is how a team works: what one agent creates, another examines, and only what holds up is delivered.

### How do I build from source?

You need the Rust toolchain and Cargo (edition 2024), Swift 6 (Xcode or the Command Line Tools), [just](https://github.com/casey/just), and Node.js 22.19 or later with its npm. The first use of an agent needs network access to download its runtime.

```sh
just install   # build the web version, then the service (which embeds it), and install to ~/.janus/bin/janus
just start     # run as a service: starts automatically at login (macOS); just run runs it in the foreground
just mac       # run the app from source and connect it to this service
```

`just dmg` builds `Janus.app` and a DMG locally. For development, `just dev` starts the service from source. Running `just` without arguments lists every command.

The repository holds code only. Janus data, runtimes, configuration and logs live in `~/.janus`; see [Deployment](docs/operations/20261031-deployment.md).

## Concepts

- **Agent**: A launchable coding agent (Codex, Claude Code, OpenCode, Grok, Antigravity or Pi) with its own configuration directory and credentials.
- **Chat**: Working one-on-one with an Agent or a digital employee, outside any team. Without a project it works in a fresh directory that is deleted with the chat; with one it edits that folder directly, and deleting the chat leaves the folder as it is.
- **Employee**: A digital employee: an agent bound to a name, avatar, duty, instructions, model, reasoning effort and permission mode. The defaults are a team of five (lead, product, engineering, quality, marketing) plus an Old Friend and the Recruiter.
- **Team**: Each item under Team in the sidebar, made of a local directory, a group of digital employees with one lead agent, and shared context that every run and Loop starts from.
- **Lead agent**: An employee with **Can Be Lead** turned on, bound to Codex, Claude Code, OpenCode or Grok. It drives the goal with `/goal`, delegates, checks the results and delivers. Loops are run by it too.
- **Collaborator agent**: Any other employee on the team. It takes the subtasks the lead agent delegates.
- **Run**: A goal given to a team, followed from creation through delivery and acceptance.
- **Subtasks and board**: The work the lead agent delegates, each with an assignee, dependencies and acceptance criteria. Progress and questions go on the shared board.
- **Loop**: A team's lead agent on a schedule, in your time zone. It dispatches runs and asks you questions, and both land in the inbox.
- **Inbox**: Everything waiting on you across all teams.
- **Team memory**: Memories agents keep in a team's runs for the runs after them. After a few delivered runs the lead agent merges duplicates and removes what is out of date; you can see each change and undo it. When the team's folder is a Git repository, consolidating also reads its commit messages and changed files (not the code or authors), so a new team starts with memories.
- **Artifact**: A web page an agent publishes for you. Each publish is a new version that opens in your browser; comments and forms go back to the session that published it.
- **Library**: Skills and MCP servers, kept once and given to every employee. Import skills from a GitHub repository or a local folder, or write them in the app; add MCP servers with a form, pasted JSON, or one click from Recommended.
- **Phone access**: Phones and browsers paired from the Mac with a QR code, using the web version.
- **Steward**: Your personal steward. It reads the folders, notifications, Apple apps and accounts you add and what you said in Claude Code, Codex, Pi and your Janus chats and teams, keeps a wiki of you and your follow-ups, tidies the folders you allow, and drafts goals for the teams you allow. The only part of Janus that talks in WeChat.

## Documentation

Engineering documentation starts at [docs/index.md](docs/index.md). It is written in Chinese.

- **[Architecture](docs/architecture/index.md)**: Components and data flow, modules and startup order, storage layout, runtime management, macOS app, web client
- **[Domains](docs/domains/index.md)**: Glossary, what the lead agent, collaborators and orchestrator each do, run lifecycle, goal mode and shared board, agents / employees / teams and permission modes, chats, artifacts, Loops, team memory, library, steward
- **[Interfaces](docs/interfaces/index.md)**: HTTP API, events, board MCP tools, ACP integration, the `janus` command, configuration
- **[Operations](docs/operations/index.md)**: Deployment, CI and releases, runbook, testing, security boundaries
- **[Decisions](docs/decisions/index.md)**: Architecture decision records (ADRs)
- **[Research](docs/research/index.md)**: Reports on external multi-agent and agent-team work, with takeaways for this project
- **[Review](docs/review/index.md)**: Code review and audit reports

Outreach posts (in Chinese) are in [docs/blog/](docs/blog/). Every release and what it changed, fixes included, is in the [changelog](CHANGELOG.md). Agents working in this repository should read [AGENTS.md](AGENTS.md) first (`CLAUDE.md` points to the same file).

The screenshots and the demo on this page show demonstration data in the real app.

## License

Janus is released under the [MIT License](LICENSE).
