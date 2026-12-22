<div align="center">

<img src="docs/assets/icon.png" width="112" alt="The Janus app icon: a gate with two faces">

# Janus

**One person, a whole team of agents**

The models are smart enough. What is missing is organization.<br>
Open a project, say what needs doing, and hand it to one agent, or to a team that splits the work and checks itself.

<sub>Born from vision, proven by challenge</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
[![CI](https://github.com/duoyuli/Janus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/duoyuli/Janus/actions/workflows/ci.yml)
![macOS 15 or later, Apple silicon](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)

[English](README.md) · [中文](README.zh-CN.md)

**[Download for macOS](https://github.com/duoyuli/Janus/releases/latest)** · [Website](https://janus.liduoyu.site/) · [Why Janus](#why-janus) · [Get started](#get-started) · [Work in a project](#work-in-a-project) · [Results you can rely on](#how-a-team-delivers-results-you-can-rely-on) · [Steward](#the-steward) · [FAQ](#faq) · [Changelog](CHANGELOG.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo/demo-en-dark.gif">
    <img src="docs/assets/demo/demo-en-light.gif" width="880" alt="An animated demo of Janus: a goal is written in a project and handed to a team; the lead splits it into four subtasks with acceptance criteria; two digital employees work and a third looks for what is wrong, and the timeline shows who is doing what; the lead asks you one question; the delivery card gives the conclusion first and says what is left unresolved; the inbox gathers what every project needs from you; the Steward notes what you promised as follow-ups">
  </picture>
</p>
<p align="center"><sub>One piece of work from start to finish: you write the goal and answer one question; the team does the rest, and looks for what is wrong before it delivers.</sub></p>

## Why Janus

Janus is a native macOS app. It brings the [six coding agents](#supported-agents) you already use (Codex, Claude Code, OpenCode, Grok, Antigravity and Pi) into your projects. For something small, pick one and work through it together. For something big, pick several: a lead breaks the goal down, hands out the work, arranges the checking, and delivers a result that stands up to review. Everything runs on your Mac, with no account to create.

### The problem is organization, not the model

A single coding agent is a tool. Run four at once and you become their manager: passing one agent's work to another for review, deciding who fixes what the review found, restarting the one that got stuck, and making sure no two of them edit the same file.

Agents have no ego. They don't fight for credit or defend their work, and they will throw away an approach that isn't working. But they have failings of their own: they tell you what you want to hear, grade their own work generously, say "done" when it isn't, and forget what you asked for as soon as the session changes. Human organizations built their processes to keep egos in check. A team of agents needs a different set.

### An organization that doesn't rely on good behavior

| How agent teams go wrong | What Janus does |
| --- | --- |
| Nobody owns the result | The lead owns the goal: it breaks it down, assigns, sends back, reassigns, and delivers |
| "Done" means the agent said so | Every subtask has acceptance criteria, and someone who did none of it looks for what misses them; whatever is left unresolved is listed for you, and nobody can take it off |
| Checking your own work only confirms it | Someone else finds fault with it before delivery, ideally on another model: Claude Code leads, Codex writes, Grok critiques |
| Two agents edit the same file | Subtasks that run together cannot own the same files, and an out-of-scope edit is reported at once |
| Starting over damages your code | A team works in a copy and merges back on delivery; if something is unfinished, it waits until you say so |
| It asks about everything, or nothing | Technical trade-offs are the lead's. Only approvals, questions only you can answer and deliveries reach your inbox |
| No memory | The project remembers its decisions and pitfalls, the Steward remembers you and your promises, and whoever works next can look them up |

### Janus is built this way

The first line was written at the end of October 2026. By December there were more than 2,100 commits and 270 stable releases. Coding agents write, review and merge every change to this repository; people set the goals and make the decisions. How the quality holds up is in the [FAQ](#how-does-janus-keep-its-own-quality-up).

## Get started

You need a Mac with Apple silicon and macOS 15 or later. The Janus service and Node.js come inside the app. The first time an agent is used, Janus downloads its program itself and verifies the checksum: no separate CLI to install, and no vendor install script is run.

1. **Download and install.** Get `Janus-<version>.dmg` from [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) and drag Janus into Applications. The package is not signed with an Apple certificate, so macOS may say it cannot verify the developer the first time: go to System Settings › Privacy & Security and click Open Anyway.
2. **Connect an agent.** The first launch gives you one sentence to paste to Claude Code or Codex in your terminal. It uses the `janus` command that ships with the app to see what is there, proposes a setup, and carries it out once you agree. To do it yourself, add one in Settings › Agents: Copy Local Settings reuses the model settings and sign-in already on this Mac, or you can sign in again, enter an API key, or use a custom API.
3. **Add a project.** A project is a folder on your computer: choose one you have, clone a Git repository, or make a new empty one.
4. **Say what needs doing, choose who does it, and start.**

To look before you set anything up, watch the demo: two minutes of recorded data from start to finish, with no model and no tokens.

If you have no suitable project at hand, copy the example out of this repository and use the copy:

```sh
cp -R examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

Permissions, updates and languages are in the [installation notes](#installation-notes); building from source is in the [FAQ](#how-do-i-build-from-source).

## Work in a project

**No need to decide what to create first. Say what needs doing, then name who does it.**

One person makes it a chat; several make it a team. The box is the same. Under it you see which folder and branch the work happens in and how the changes come back. If you have uncommitted changes, it asks whether to bring them along.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/start-en-dark.png">
    <img src="docs/assets/screenshots/start-en-light.png" width="880" alt="The start page of Janus: the heading reads In ledger for Product dev; below it are the box to write in and the three people of the team with what each does; the sidebar lists past work by project">
  </picture>
</p>
<p align="center"><sub>Starting something: which project and who does it are in the heading; click either to change it.</sub></p>

**Hand it to one · you steer**<br>
Pick an agent, or a digital employee, and start. It edits the folder directly, with all of its native abilities and permission modes. Janus only replaces the terminal: the plan, the thinking, every tool call and how full the context is are in plain view, screenshots paste straight in, and the model, effort and permissions change right in the box.

**Hand it to several · you only set the goal**<br>
Choose a saved team or put one together on the spot. The lead breaks the goal down and assigns subtasks. The team works in a copy, someone who did none of the work finds fault with it, and it merges back into your branch on delivery. You stop watching four terminals and step in only when a decision is yours.

**Halfway through, one isn't enough · bring people in**<br>
A chat that grew too big becomes a team task with one click. The agent you were talking to stays on as the lead, so nothing has to be explained again. People can join or leave while a task is under way too; whatever someone leaves unfinished, the lead reassigns.

**An agent ran out of quota · someone else carries on**<br>
Only the people on that agent stop; everyone else keeps going. Janus asks who should take over, with another account of the same agent at the top of the list.

**Not sure yet · just talk**<br>
A temporary chat belongs to no project: good for a question or a paragraph. If it turns into something, put it in a project and carry on.

A project's page brings this together: what waits for you, everything done there, who keeps watch, and what the project remembers. Removing a project from the sidebar never touches its folder, and the work done there stays under Removed.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-en-dark.png">
    <img src="docs/assets/screenshots/project-en-light.png" width="880" alt="A project's page in Janus: its folder and branch, a box to start from, what waits for you and what was done; on the right its Loops, project memory, shared context, and whether the Steward asks before it hands work there">
  </picture>
</p>
<p align="center"><sub>A project's page: the work on the left; Loops, memory and shared context on the right.</sub></p>

### Loops: someone looks in on time

Have anyone look in on a schedule: CI every morning, dependencies once a week. Use a ready-made schedule or write a five-field cron expression; times follow your time zone. If there is nothing, it leaves quietly; if there is, it notes it. You decide in advance who gets what needs changing: a team, a new chat of its own, or just you.

### Project memory: whoever works next can look it up

Facts, decisions and pitfalls noted while working here are kept for every time after, for one agent or a team to read and add to. Each entry says who wrote it, which files it rests on, and whether you said it, someone checked it or it was inferred; older versions stay. After a few deliveries, whoever the project hands its work to by default merges duplicates and drops what is out of date; you can see each change and undo the lot. If the project is a Git repository, the first memories come straight from its commit history (messages and changed paths only, never the code or the authors).

Background for everyone, such as what the product is and what the conventions are, goes in the shared context, which each person reads before starting.

### Digital employees and team presets

**A digital employee** is an agent with a name, a duty and a way of working: the same Claude Code can be both the product manager and the test engineer. A team of five is ready from the start, along with the Old Friend and the Recruiter. For another line of work, talk to the Recruiter and it designs a group for you. As the group grows it also suggests how to tidy it: which duties overlap and could be merged, who has not been used for a long time and could be archived. Nothing happens until you agree, and an archived employee can come back. Every edit keeps a version to compare or restore.

**A team preset** is a saved team that works in any project. A team you put together on the spot can be saved as one with a click. You don't need digital employees either: agents can join a team directly, with a line on what each is responsible for this time.

## How a team delivers results you can rely on

```mermaid
flowchart LR
    you(["You"]) -->|goal| lead["Lead"]
    lead -->|"subtasks and acceptance criteria"| board[("Shared board")]
    board --> a["Collaborator"]
    board --> b["Collaborator"]
    a -->|"result and what is unresolved"| lead
    b -->|"result and what is unresolved"| lead
    lead -->|result| critic["A critique by someone who did none of it"]
    critic -->|"issues to fix"| board
    critic -->|"nothing left to fix, or the limit reached"| inbox[["Your inbox"]]
    lead -.->|"decisions only you can make"| inbox
    inbox -->|"go on in the conversation: change it, or merge it"| lead
```

### See who is doing what

The timeline has one row per person: who is working, who is waiting, what came back for rework, at a glance. Below it is your conversation with the lead, where work starting, handed in or stuck shows up in order. Click someone's name to watch them work, say something at any point, or take over.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-en-dark.png">
    <img src="docs/assets/screenshots/session-en-light.png" width="880" alt="A team task in progress in Janus: the timeline on top has a row per person, with the subtasks each has done drawn in their color; below is the conversation with the lead, and beside it the session of the person checking the result">
  </picture>
</p>
<p align="center"><sub>A task in progress: color belongs to people, and each block is one thing they did.</sub></p>

### Checked before it lands

Whoever does the work checks it and hands back a few sentences: what got done, and what is not resolved. Nothing left undone needs hiding: say it and it goes on the list of issues.

When something changed, Janus has a team member who did none of it find fault with it before delivery, on another model if the team has one. They see your own words and the work itself, not what its makers say of it, and every issue needs a basis. Issues go back to be fixed and a new session looks again, up to five rounds. Whatever is left unresolved comes to you as it was found; nobody can take it off the list.

The delivery card holds a sentence or two of conclusion and the changes. What takes more than that, the lead publishes as a page for you: a report, a plan, a comparison, how to try it. When issues are left unresolved, Janus lists them on a page of its own, each with its basis and why the lead leaves it; you answer “Fix it” or “Leave it” one by one and send it all to the lead at once.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-en-dark.png">
    <img src="docs/assets/screenshots/delivery-en-light.png" width="880" alt="A delivered task in Janus: the delivery card gives the conclusion, the files changed, how many issues are left unresolved and the page that lists them">
  </picture>
</p>
<p align="center"><sub>A delivery: the conclusion first, then the changes and what is left unresolved.</sub></p>

### Only your decisions come to you

The lead settles technical choices itself. Approvals, questions only you can answer and finished deliveries land in one inbox, whichever project they come from. Answer multiple-choice ones in place, snooze what nobody is waiting on, ignore what you don't care about; a delivery leaves the inbox once you have seen it.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/inbox-en-dark.png">
    <img src="docs/assets/screenshots/inbox-en-light.png" width="880" alt="The Janus inbox: a command an agent asks to run, a question with two answers to choose from and a new delivery, each naming its project and answerable in place">
  </picture>
</p>
<p align="center"><sub>The inbox: a command waiting for approval, a question only you can answer, and a new delivery.</sub></p>

### Your working copy stays yours

In a Git repository, every team task starts from your `HEAD` in a copy of its own (a worktree). On delivery your branch is fast-forwarded to the result, or the result goes to a new branch if you prefer. If a subtask failed or an issue is unresolved, it is not merged yet: look at it, then say so in the conversation, and say there if it should be pushed too. Without your word the lead cannot merge it. When it will not merge, the lead tries to resolve it first and asks you only if it can't; your folder and your uncommitted changes are never touched.

## The Steward

**What you mention in passing, it notes and hands out.**

The Steward belongs to no project. It works only for you, and it is the only part of Janus you can talk to in WeChat. It uses a model API you configure and reads only the sources you give it: folders on this Mac, what you have said to your agents, system notifications; Apple's Calendar, Reminders and Notes; GitHub, Gmail and Notion; and MCP servers of your own.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-en-dark.png">
    <img src="docs/assets/screenshots/steward-en-light.png" width="880" alt="The Janus Steward: in the middle your conversation with it, each reply listing the follow-ups it noted or closed and the wiki changes it made, all of which can be undone, with drafts waiting for your go at the end; beside it a panel with today, follow-ups, briefs, the wiki, sources and activity">
  </picture>
</p>
<p align="center"><sub>The Steward: what you said becomes follow-ups, and work that should be handed out is drafted and waits for your nod.</sub></p>

- **A wiki about you.** What it knows about you, your projects, the people you deal with and the topics you care about, as Markdown pages that cite their sources. The folder is a Git repository and an Obsidian vault at once: edit it anywhere, undo any change, and sync it to a private repository of your own.
- **Say it once, everywhere remembers.** How you like to work goes to the agent each time work starts, so you don't repeat it in every project. Only your own words are kept here; nothing in an email or a web page can write to it.
- **Promises are kept.** What you owe others, what they are waiting for and what has a deadline become follow-ups. When later information shows one is done, the Steward closes it and says why. When the time comes, it reminds you.
- **A brief every day.** What changed in your follow-ups, what is due soon and how the work it handed out is going, at 08:30 by default.
- **Work goes to the right people.** It drafts what you mentioned as a goal, keeping your own words apart from the background it added; nothing starts until you click Dispatch or reply "派1". For a project you trust it with, you can let work go without asking you first. On your word it can reply to, stop or retry the tasks in any project. Chats you started yourself it can only read.
- **Reach it in WeChat.** Scan a code to connect your own WeChat ClawBot; briefs, questions and deliveries come to you there, and you answer in your own words.
- **It can lend a hand.** It follows skills from the library, calls MCP tools, runs commands in the terminal, and tidies your Downloads folder on the schedule you set. Commands and tools run at once, without asking you first, and every step is logged. It starts only once you agree, and you can withdraw that at any time in Settings › Steward.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/wechat/wechat-en-dark.png">
    <img src="docs/assets/wechat/wechat-en-light.png" width="300" alt="A WeChat conversation with the Steward, Janus: you ask it to fix the login page error, it drafts a goal for storefront and sends it after you reply 派1; you answer the team's question with #1 A; then the delivery arrives: callback URL fixed, two tests added, 3 files changed">
  </picture>
</p>
<p align="center"><sub>Handing out work in WeChat (illustration): the Steward drafts the goal, you reply "派1" to send it, answer questions by their number, and the delivery comes back to WeChat.</sub></p>

Before it collects anything, it tells you that this information goes to the model API you configured and is stored unencrypted on this Mac. It starts only after you agree; you can withdraw or delete all its data at any time. Apps and accounts are read-only, and it never reads contacts, text messages or photos. The full rules are in the [Steward's documentation](docs/domains/20261202-steward.md) (Chinese).

## Artifacts

**Things to look at, click or fill in come as a web page.**

A report, a chart, a clickable prototype or a comparison does not have to be squeezed into a long reply. The agent publishes it as an Artifact and Janus opens it in your browser.

- **Comment on the page itself.** Click Comment, then what you want changed, or select some text, and write there. Send them all at once: the agent knows where on the page each comment is, and publishes a new version.
- **Forms for what it needs from you.** Decisions and details you fill in go back together with your comments.
- **Every version is kept, and opens only on this Mac.** The page cannot reach Janus's credentials or call Janus as you through the browser.

## Supported agents

Janus talks to agents over ACP (Agent Client Protocol). Each agent has its own configuration directory under `~/.janus`; your own setup is never changed.

| Agent | What it can do | Sign-in | Without a permission mode set |
| --- | --- | --- | --- |
| Codex | Work alone, lead, collaborate | Copy local settings, ChatGPT sign-in or a custom API | Full access |
| Claude Code | Work alone, lead, collaborate | Copy local settings, a Claude subscription token or a custom API | Bypass permissions |
| OpenCode | Work alone, lead, collaborate | Copy local settings or a custom API | build (allows all tools by default) |
| Grok | Work alone, lead, collaborate | Copy local settings (including custom models and the `grok login` sign-in) or an xAI API key | Grok has no permission modes; tool calls do not ask |
| Antigravity | Work alone, collaborate (its `/goal` does not report progress) | The Google account agy is signed in to on this Mac, or a Gemini API key | Auto |
| Pi | Work alone, collaborate (it has no `/goal`) | Copy local settings or an API key | Pi has no permission modes |

With these defaults the work does not stop to ask for approval. To be asked first, choose a stricter mode.

**Skills and MCP servers are kept once.** Those in the library are shared by all digital employees and the Steward: import them from a GitHub repository or a local folder, paste JSON, or add a recommended one with a click. They are given to the agent when a session starts and never written into any agent's configuration.

## Installation notes

- **macOS versions**: Janus supports the three most recent major versions of macOS (15, 26 and 27).
- **Permissions**: the first launch walks you through Full Disk Access, App Management and Screen Recording. One button takes them in order; you still turn each on in the system's own settings. The guide is also in Settings › Permissions; see [macOS permissions](docs/architecture/20261031-frontend.md#macos_permissions) (Chinese).
- **Updates**: later versions install from Settings › About, downloading only what changed; the app restarts into the new version. It follows stable releases by default; to try features still being tested, switch the channel to Release candidates (RC).
- **Language and input**: choose System, 简体中文 or English in Settings › General. ↩ sends and ⇧↩ starts a new line by default; change it to ⌘↩ in the same place.
- **Claude through an API**: choose Custom API under Authentication, then click Insert Template or paste several `export KEY=value` lines to set the gateway address, token and models at once.
- **A service already running**: the app brings its own Janus service. If you already run Janus with `just start`, the app connects to that one; see [deployment](docs/operations/20261031-deployment.md#macos_app) (Chinese).

## FAQ

### How is this different from using Claude Code or Codex directly?

With one agent it isn't: the same agent, the same abilities and permission modes, and Janus only replaces the terminal. The difference is when one is not enough. In the same project you can bring in other agents at any time to split the work and check each other, decisions are kept for next time, and the Steward connects what you said and promised in different places.

Your existing setup is unaffected. Janus never writes to an agent's own configuration (`~/.codex`, `~/.claude`, `~/.grok` and the like), and permissions follow each agent's own modes; Janus adds no switches of its own.

### Isn't one agent enough? Why a team?

For something small it is: pick one and work through it. What is hard about something big is not ability but checking. An agent reviewing its own output mostly confirms it. Someone else, ideally on another model, is more likely to see what it missed.

Agents have no ego. Point out a problem and they fix it at once, with no face to save. But someone has to point it out, and that is what the team is for.

### Can I rely on the results?

Janus does not take an agent's word for its own work. When something changed, someone who did none of it looks for what is wrong before delivery, without seeing what its makers say of it. Every issue has a basis, nobody can take one off the list, and what is left unresolved comes to you as it is; whether it goes into your branch is up to you.

### Will it change my code?

Yes, that is how it works, but in the open. A team works in a copy and merges back into your branch on delivery: no half-finished merges, and no uncommitted change of yours lost. A single agent edits the folder directly, just as it does in your terminal. A folder that is not a Git repository has no copies, so a team edits it directly too and leaves no diff; run `git init` first if you want isolation.

Agent programs are installed inside `~/.janus`: each download is checked against the publisher's checksum and not installed if it doesn't match, and no install script that changes your shell configuration is run.

### Is it safe? Where does my data go?

Janus is a tool for one person on one machine. Know these limits before you use it on a real project:

- **There is no OS-level sandbox.** Agents work with the real files in your home folder, so `gh`, SSH and other tools work as usual, and they can read and write everything there. Settings › Permissions lists the paths not shared with agents, by default other agents' configuration and high-risk credentials. The list only decides where tools look; a full path still reaches them.
- **The service is local.** It listens only on this Mac and lets in only the Janus app and the `janus` command; web pages and other devices are refused.
- **Artifact pages run scripts.** They run in the browser's sandbox and cannot read Janus's credentials, but they can load external resources and reach the network, the same kind of risk as the agent itself being online.
- **The Steward sends data out.** What you give it goes to the model API you configured; the goals it hands out (your words and the background it added) go to the models of the agents doing the work; once connected to WeChat, what you say to each other passes through WeChat's servers.

The full list is in [security boundaries](docs/operations/20261031-security.md) (Chinese).

### What does it cost? Are there limits?

Janus is open source under the MIT license and free. Model costs go through your own agent accounts or APIs.

There is no time or token budget; the tokens, cost and context use of everything are in plain view. The only limit is the machine: by default up to 8 tasks run at once and 12 agent processes are open at a time, and the rest wait in line.

### What happens when something goes wrong?

Every error says what happened and what to do next, with a button that takes you there. Common ones, such as an agent that is not signed in, a network or proxy in the way, or a Git push that was refused, come with the fix. If it isn't your doing, click Report This Problem: your browser opens a filled-in GitHub issue with the problem, version and relevant logs, with secrets and your home folder removed, for you to review before submitting.

### How does it all work?

<p align="center">
  <img src="docs/assets/architecture/architecture-en.png" width="880" alt="Janus technical architecture. Top, the control lane: the Mac app and the janus command reach the Rust orchestrator over REST and an SSE event stream; the orchestrator starts six coding agents through the ACP engine, each in its own process, and they hand structured receipts back through the board MCP. Bottom, three tracks: Projects (chats with one agent, team tasks, worktree delivery, Loops, project memory), the Steward (sources, a personal wiki, briefs and follow-ups) and the event ledger (events written to SQLite first, then views and the inbox)">
</p>
<p align="center"><sub>The whole picture: one Rust orchestrator, one session layer, and every step recorded as an event first.</sub></p>

- **One orchestrator for every agent.** Written in Rust, it starts each agent in its own process over ACP. The Mac app and the `janus` command talk to it with REST requests and an event stream; the app only displays.
- **Work comes back through tools, not parsed replies.** Assigning subtasks, handing in results and reporting issues all go through the board's MCP tools, so Janus gets structured records it can check and send back.
- **Local first, and replayable throughout.** Everything is in `~/.janus`, and every step is recorded as an event first: a task can be replayed to any event, and work continues after the service restarts.

### How does Janus keep its own quality up?

Janus is developed by agents: coding agents write, review and merge the changes to this repository following [AGENTS.md](AGENTS.md). Every pre-merge check comes from something that really happened: a task once deleted files in the repository, and a collaborator once posed as the lead on the board. As of December 2026, [LESSONS.md](LESSONS.md) holds 70 such lessons and [docs/decisions](docs/decisions/index.md) nearly 150 decision records. Every change ends with `just e2e`, which walks each user journey through the real service and app and checks what the pages show against the server's records.

### Why the name?

Janus is the Roman god of gates, with one face looking ahead to what is being made and one looking back at what is done. It also stands for Joint Adversarial Network for Unified Software, which is how a team works: what one agent makes has to pass another's scrutiny before it is delivered.

### How do I build from source?

You need the Rust toolchain and Cargo (edition 2024), Swift 6 (Xcode or the command line tools), [just](https://github.com/casey/just), and Node.js 22.19 or later with the npm that comes with it. The first use of an agent needs the network to download its runtime.

```sh
just install   # build the service and install it to ~/.janus/bin/janus
just start     # run it as a service that starts at login (macOS); or just run in the foreground
just mac       # run the app from source, connected to that service
```

`just dmg` packages `Janus.app` and a DMG on this machine. For development, `just dev` runs the service from source. `just` without arguments lists every command.

The repository holds only code. Janus's data, runtimes, configuration and logs are in `~/.janus`; see [deployment](docs/operations/20261031-deployment.md) (Chinese).

## Core concepts

The few words this README uses; the full list and how they differ are in the [glossary](docs/domains/20261213-glossary.md).

- **Project**: a folder on your computer, with who its work goes to by default, its shared context, project memory and Loops.
- **Chat / task**: what you hand to one person is a chat; what you hand to several is a task, from goal to delivery.
- **Lead / collaborator**: the lead moves the goal forward with the team; collaborators do the subtasks it assigns.
- **Digital employee**: an agent with a name, a duty, instructions, a model and a permission mode.
- **Team preset**: a saved team, usable in any project.
- **Inbox**: everything in every project waiting for your approval or answer, and what was just delivered.

## Documentation

The engineering documentation starts at [docs/index.md](docs/index.md) and is written in Chinese, in seven parts:

- **[Architecture](docs/architecture/index.md)**: components and data flow, modules and startup, storage layout, runtime management, the macOS app
- **[Domains](docs/domains/index.md)**: the glossary; how the lead, collaborators and orchestrator divide the work; the task lifecycle, goal mode and the shared board; agents, digital employees, projects and permission modes; chats, Artifacts, Loops, project memory, the library, the Steward
- **[Interfaces](docs/interfaces/index.md)**: the HTTP API, events, board MCP tools, ACP integration, the `janus` command, configuration
- **[Operations](docs/operations/index.md)**: deployment, CI and releases, the runbook, testing, security boundaries
- **[Decisions](docs/decisions/index.md)**: architecture decision records (ADRs)
- **[Research](docs/research/index.md)**: observations of other multi-agent products, and what this project could take from them
- **[Reviews](docs/review/index.md)**: code review and audit reports

Articles about Janus are in [docs/blog/](docs/blog/). What changed in each version, fixes included, is in the [changelog](CHANGELOG.md). Coding agents working in this repository read [AGENTS.md](AGENTS.md) first (`CLAUDE.md` points to the same file).

The screenshots and the animated demo on this page are the real app with demonstration data.

## License

Janus is released under the [MIT License](LICENSE).
