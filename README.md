<div align="center">

<img src="docs/assets/icon.png" width="112" alt="The Janus app icon: a gate with two faces">

# Janus

**Your agent team and your personal agent, on your Mac.**

A lead agent runs a team of Codex, Claude Code and Pi, and every result is checked before it lands.<br>
A personal agent reads what you point it at, keeps a wiki of you that you can edit, and passes what needs following up on to the team.<br>
Only the decisions that are yours reach you.

<sub>Creation challenged, Perfection forged.</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
[![CI](https://github.com/duoyuli/Janus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/duoyuli/Janus/actions/workflows/ci.yml)
![macOS 15 or later on Apple silicon](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)

[English](README.md) · [中文](README.zh-CN.md)

**[Download for macOS](https://github.com/duoyuli/Janus/releases/latest)** · [Get started](#get-started) · [How it works](#how-it-works) · [Features](#features) · [Documentation](#documentation) · [Changelog](CHANGELOG.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-en-dark.png">
    <img src="docs/assets/screenshots/delivery-en-light.png" width="880" alt="A delivered run in Janus: the lead agent mentions you in the conversation to accept it, the delivery card says what changed and how each subtask's criteria were checked, and the four finished subtasks are listed beside it">
  </picture>
</p>
<p align="center"><sub>One goal, delivered: three subtasks by one employee, an independent verification by another, 8 of 8 criteria met, and two things left for you to look at.</sub></p>

Janus is a native macOS app that organizes the coding agents you already use into a team. You give a goal to a lead agent. It does the work itself or splits it among digital employees, checks what comes back, and delivers. Apart from the teams, a personal agent works for you alone: say something on the Mac or in WeChat and it can pass the work on to a team. Everything runs on your machine, and every session, subtask, approval and delivery is recorded as an event you can replay.

## Highlights

**The team** works on your projects.

- **A lead agent owns the goal.** It decides what to do itself and what to delegate, sends work back, reassigns it, and delivers. You stop managing four terminals.
- **One team, three kinds of agent.** Each digital employee is bound to Codex, Claude Code or Pi, with its own model, instructions and permission mode. A team can mix all three.
- **[Checked before it lands.](#checked-before-it-lands)** Every subtask carries acceptance criteria and comes back with evidence for each. Another employee can verify the diff independently, and Janus adds what it found itself.
- **[One inbox for what is yours.](#only-your-decisions-reach-you)** Approvals, questions only you can answer and deliveries to accept, from every workspace. Technical choices stay with the lead agent.
- **[Loops.](#from-a-run-to-a-loop)** Put a workspace's lead agent on a schedule. It looks around, dispatches runs, and asks you only what you must decide.
- **[Unblock it from your phone.](#unblock-it-from-your-phone)** Pair a phone with a QR code and answer what a run is stopped on, over your local network or Tailscale.

**[The Personal Agent](#a-personal-agent-preview)** works for you alone (preview).

- **Reads what you point it at.** Folders, what you said in your agent sessions, and notifications from the apps you pick, through a model endpoint you configure.
- **Briefs, follow-ups and a wiki of you.** One brief a day, the promises you make turned into follow-ups you can pass to a team in one click, and what it knows about you kept as a wiki (Another Me) that you can edit here or in Obsidian, each item with where it came from.
- **Speaks up, and answers in WeChat.** It decides which notifications are worth telling you, and you can talk to it from WeChat on your phone.
- **Passes work on to your teams.** Say it once and it writes a goal for a workspace you allowed; the team's questions and deliveries come back into your conversation.
- **Proposes, never acts alone.** It collects nothing until you agree, folder changes wait for your approval item by item, and it passes work only to the workspaces you allow, each of which can be set to ask you first.

**Underneath**

- **Local-first and replayable.** One Mac, no account. Data lives in `~/.janus`, and every step is an event, so a run replays to any point and continues after a restart.
- **Your setup stays yours.** Each run works in its own Git worktree and merges back on delivery. Janus never writes `~/.codex` or `~/.claude`.
- **[Built by agents.](#built-the-same-way)** Janus's own changes are written, reviewed and merged by coding agents, under rules that each come from something that went wrong.

## Get started

Janus needs an Apple silicon Mac on macOS 15 or later. The app bundles the Janus service and Node.js, and the agents' adapters bundle their CLIs, so there is nothing else to install.

1. **Download** `Janus-<version>.dmg` from [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) and drag Janus into Applications. On first launch macOS may say the developer cannot be verified (the package is not signed with an Apple certificate): open System Settings › Privacy & Security and choose Open Anyway. A short guide then walks you through the steps below; see it again under Settings › General › Guide.
2. **Add an agent** under Settings › Employees and run the configuration check. Choose **Copy Local Settings** to start from the model settings and sign-in already on this Mac, or sign in again, or use a custom API.
3. **Bind employees to the agent**, choose a model and permission mode, and turn on **Can Be Lead** for the ones that should lead. A default team of five is ready to use.
4. **Create a workspace**: a directory, its team, and its lead agent.
5. **Enter a goal** on the workspace home page and choose **Send to Lead**.

Steps 2 and 3 can also be left to Claude Code or Codex in your terminal: choose **Set Up with an Agent** (on the Get Started bar and under Settings › Employees) and send it what is copied. It runs the `janus` command that comes with Janus to see what is set, proposes a plan, and once you confirm it adds the agents, binds the employees and sets the personal agent's model. Credentials reach the command only through the clipboard or an environment variable, never in a command line or its output.

No project at hand? Copy the bundled example out of the repository and use the copy as a workspace:

```sh
cp -R examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

Permissions, updates, the example and building from source are covered in [Installation notes](#installation-notes).

## Why Janus

One coding agent is a tool. Run four at once and you become their manager. You carry one agent's output to another for review. You decide who fixes what the reviewer found. You restart the one that stalled and keep two of them from editing the same file.

The models are good enough. What is missing is the organization around them: someone who owns the goal, a place where work and questions are visible, a rule for what reaches you, and a way to check the result before it lands. Janus is that organization.

The name is the Roman god of gates, with one face turned toward what is being created and one toward what has been done. It is also an acronym, Joint Adversarial Network for Unified Software, and that is how Janus works: what one agent creates, another examines, and only what holds up is delivered.

## How it works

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

1. **You give a goal** in a workspace: a local directory and a team of digital employees, one of them the lead agent.
2. **The lead agent drives the goal** with `/goal`. If the goal is small, it does the work in its own session. Otherwise it submits subtasks, each with an assignee, dependencies and acceptance criteria. Janus validates them before they run.
3. **Collaborator agents do the subtasks**, each in its own session. Progress, blockers and questions go on the shared board. They do not message each other; everything goes through the lead agent. Once it has delegated, the lead agent only coordinates: it sends work back, reassigns it, or checks the results, and never takes the work over.
4. **The lead agent delivers.** You accept the result, or ask for changes and get a new delivery.

## Features

### Checked before it lands

Every subtask carries acceptance criteria. The agent that did it answers each one with evidence and says how it knows: a test it ran, a command it ran, code it read, or reasoning alone. Janus sends back a result that leaves a criterion unanswered. The lead agent can also assign an independent verification: another employee is given the diff and returns a verdict.

The delivery (the screenshot at the top) puts the lead agent's conclusion first, then counts what was run and what was only claimed, then lists what needs your eyes. Each item says where it comes from: a question the lead agent left for you, or something Janus found itself, such as a criterion that was not met, a subtask that changed files without independent verification, or a file the lead agent edited on its own.

### Only your decisions reach you

The lead agent settles technical choices and trade-offs itself. Approvals, decisions it hands to you and deliveries waiting for acceptance reach one inbox, from every workspace. Choices are answered in place, what nobody is blocked on can wait until later, and anything can be ignored.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/inbox-en-dark.png">
    <img src="docs/assets/screenshots/inbox-en-light.png" width="880" alt="The Janus inbox with four items from three workspaces: two deliveries waiting for review, a command an agent asks to run, and a question from the lead agent with two answers to choose from">
  </picture>
</p>
<p align="center"><sub>The inbox: a delivery to accept, a command an agent wants to run, a question only you can answer.</sub></p>

### Watch, steer or take over

At the middle of each run is your conversation with the lead agent. Who starts what, what comes back, what gets reworked and what gets stuck appear there as they happen, and what needs you mentions you. Each collaborator's work log has a tab of its own: its plan, its thinking, each tool call and how much of its context is used. One click to watch it work, steer it or take over.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-en-dark.png">
    <img src="docs/assets/screenshots/session-en-light.png" width="880" alt="A run in Janus with the QA engineer's tab open, its work log in the middle: its plan two thirds done, a test run in progress, and buttons to steer or take over; beside it, the subtask's topic with what the lead agent asked for and its acceptance criteria">
  </picture>
</p>
<p align="center"><sub>A collaborator's work log, opened from its tab: an independent verification at work.</sub></p>

### From a run to a Loop

A run is one goal, from start to delivery. A Loop wakes a workspace's lead agent on a schedule you set, a preset or any five-field cron expression. It looks around, answers what a sentence can answer, and dispatches what needs changing as new runs. When a run ends, the Loop wakes to look at the result. It asks you only what only you can decide, and everything it does lands in your inbox.

There is no time or token budget. Tokens, cost and context are shown for every run and subtask, never capped. The only limit is the machine: by default up to 8 runs work at once and up to 12 agent processes stay open, and the rest wait in a queue.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/workspace-en-dark.png">
    <img src="docs/assets/screenshots/workspace-en-light.png" width="880" alt="A Janus workspace: the team, shared context and team memory, the goal box, a delivery ready to accept, two Loops on schedules, and the run history">
  </picture>
</p>
<p align="center"><sub>A workspace: its team, the goal box, what is pending, its Loops and the run history.</sub></p>

### Unblock it from your phone

Open Settings › Phone Access on the Mac, and a phone on the same local network or Tailscale network scans a QR code to pair. The Janus service serves the web version itself, so there is nothing to install on the phone. It does what you need while away: answer the inbox with a tap, see who is on each subtask and how far along, handle the approvals and questions a run is stopped on, send the lead agent a line, or start a run with one sentence. Acceptance, diffs, settings and Loops stay on the Mac.

Every paired device is listed in the Mac's settings, and unpairing one cuts it off at once. Traffic on the local network is plain HTTP, so turn this on only on a network you trust. When away, connect back through Tailscale, and never forward the port to the Internet.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/web-en-dark.png">
    <img src="docs/assets/screenshots/web-en-light.png" width="560" alt="Janus on the web on a phone: the inbox on the left, with a delivery to accept, a command waiting for approval and a choice from the lead agent; on the right a run page where the lead agent's question and a collaborator's approval are handled in place">
  </picture>
</p>
<p align="center"><sub>The web version on a phone: answer choices from the inbox, and handle questions and approvals on the run page.</sub></p>

### A personal agent (preview)

The Personal Agent belongs to no team and works for you alone. With a model endpoint you configure (OpenAI Chat Completions, OpenAI Responses or Anthropic Messages), it reads what you point it at on your Mac: folders, what you said in Claude Code, Codex and Pi sessions (not the agents' replies), and system notifications from the apps you pick.

- **Briefs.** One a day, at 08:30 by default. Every brief is kept, so you can page back to see what it read, what it noted and what came of it.
- **Another Me, a wiki of you.** What it learns about you, your projects, the people you work with and the topics you care about is written as Markdown pages, each item with where it came from. The folder is a Git repository and an Obsidian vault: edit pages here or in Obsidian, see who changed what, and undo any change. It never rewrites what you wrote; when something new contradicts it, it suggests a change and waits for you. Pages you mark private it never reads.
- **Follow-ups.** It notes what you need to follow up (promises you made, people waiting on you, deadlines) and which team it belongs to. Pass one to that team in one click after reading the goal Janus wrote; the follow-up then shows how the run is going. The brief lists what changed in the wiki, the suggestions waiting for you and the follow-ups ready to pass on.
- **Tells you on its own.** For the apps you choose, it decides which notifications are worth telling you, and holds them during quiet hours.
- **Talks in WeChat.** Scan a QR code to connect your own WeChat ClawBot. What you write there is the same conversation, and the daily brief can go there too if you choose. Only the account that scanned is listened to, and approving and settings stay on the Mac.
- **Passes work on to your teams.** On the personal agent's Teams page, give each workspace one of three choices: Off (the default), Ask me first, or Send directly. It writes what you ask as a goal for the right team, with your own words kept apart from the background it adds. When it has read notifications or folder contents, it only drafts, and waits for you to click Send or reply "派1". Janus writes the team's questions and deliveries into your conversation (and to WeChat when you asked there); reply and it passes your words to the lead. Approvals and acceptance stay on the Mac or the phone's web page.
- **Proposes, never acts alone.** It can only propose folder changes, item by item. You approve some or all, and can undo them later. It cannot send messages, delete files or pay for anything.

Before it collects anything, it explains that this information is sent to your model endpoint and stored unencrypted on this Mac, and starts only once you agree. You can withdraw at any time or delete all its data. The personal agent's API answers only the app on this Mac; paired phones cannot read it. When you connect WeChat, what you and it say there goes through WeChat's servers.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/assistant-en-dark.png">
    <img src="docs/assets/screenshots/assistant-en-light.png" width="880" alt="The Janus personal agent: its pages in the toolbar (Chat, Briefs, Context); at the head of the conversation the folder proposal waiting for approval and the follow-ups, then three exchanges, each reply listing the follow-ups, folder proposal and wiki changes it made">
  </picture>
</p>
<p align="center"><sub>The personal agent: what it noted is listed under each reply, and its plan for the Downloads folder waits for your approval at the head of the conversation.</sub></p>

### And the rest

- **Worktrees that merge back.** On a Git repository each run starts from your `HEAD` in its own worktree, and asks whether to bring your uncommitted changes along. Each delivery fast-forwards the branch you were on, or goes to a branch of its own if you choose. Janus never leaves a half-done merge in your checkout or loses your uncommitted changes; when something does not fit, the lead agent asks you.
- **Files have owners.** Subtasks that may run at the same time cannot own the same files, or the whole plan is rejected. An agent that edits a file another subtask owns is reported at once.
- **Replay and audit.** Every session, orchestration step, approval, artifact and delivery is an event. The audit log replays a run to any event.
- **Native permissions.** Each agent keeps its own permission modes, and Janus adds no second switchboard.
- **A team that learns the project.** A workspace has shared context that every run starts from, and a team memory: notes agents keep for the runs after them, each marked with who wrote it and which files it rests on. Every earlier version is kept.
- **One library for skills and MCP servers.** Kept once, given to every employee through a single skill and a single MCP server per session. No agent configuration file is written.
- **Hire by talking.** Ask the Recruiter to design a group of employees for your trade in a chat, edit what it proposes, then create them. Groups export as Markdown files.
- **Chats.** Talk one-on-one with an Agent (Codex, Claude Code, Pi) or a digital employee outside any workspace, optionally in a project folder it edits directly, with the same session view as a run.
- **Updates in place.** New releases install from Settings: only the changed parts download. The interface is in English and 简体中文.
- **Feedback in one go.** The speech bubble at the bottom of the sidebar (or Help › Send Feedback…) turns a few lines into a filled-in GitHub issue for you to submit.

## Supported agents

Janus talks to agents over ACP (Agent Client Protocol). Each agent gets its own configuration directory under `~/.janus`, so your own setup is never touched.

| Agent | In a team | Sign-in | With no permission mode set |
| --- | --- | --- | --- |
| Codex | Lead or collaborator | Copy Local Settings, ChatGPT sign-in, or a custom API | Full access |
| Claude Code | Lead or collaborator | Copy Local Settings, a Claude subscription token, or a custom API | Bypass permissions |
| Pi | Collaborator and chat (it has no `/goal`) | Copy Local Settings, or API keys | Pi has no permission modes |

With these defaults a goal runs without stopping for approvals. Choose a stricter mode per employee when you want to be asked.

## Scope and security

Janus is built for one machine and one person. Know these limits before pointing it at a real project:

- **No OS-level sandbox.** Agents see a mirror of your home directory, so `gh`, SSH and your other tools keep working. They can read and write everything in it except the paths you hide. By default those are other agents' configuration and high-risk credentials.
- **Runs change your directory.** On Git, in a worktree that is merged back on delivery. Without Git, the directory is edited in place and no diff is kept.
- **The service is local.** It lets in only the Janus app on this Mac and the phones and browsers you paired from it, over plain HTTP on the local network.
- **The personal agent sends data out.** What you point it at goes to the model endpoint you configure; the goals it passes to a team (your words and the background it adds) go to the team's agents' models.

The full list is in [security boundaries](docs/operations/20261031-security.md).

## Built the same way

Janus is developed by agents. Its own changes are written, reviewed and merged by coding agents working under [AGENTS.md](AGENTS.md). Each rule in its pre-merge checklist comes from something that went wrong: a run once deleted files inside the repository, and a collaborator agent once impersonated the lead agent on the board. More than 50 such lessons are recorded in [LESSONS.md](LESSONS.md), and more than 80 decisions in [docs/decisions](docs/decisions/index.md). Every change ends with `just e2e`, which runs every user journey on a real build of the service and the app and checks what each page shows against the service's own records.

## Installation notes

- **macOS versions.** Janus supports the three latest major versions of macOS (15, 26 and 27).
- **Permissions.** On first launch Janus shows a checklist for Full Disk Access, App Management and Screen Recording. One button walks through them in order; you still switch each one on in macOS. It is also under Settings › General › macOS Permissions. See [macOS permissions](docs/architecture/20261031-frontend.md#macos_permissions).
- **Updates.** Later releases install from Settings › General › Updates, and the app restarts into the new version. The app follows stable releases by default. To try features still in testing, set the update channel to Release candidates (RC).
- **Language.** Press ⌘, and choose Follow System, 简体中文 or English under General › Language.
- **Claude through an API.** Select **Custom API** under authentication, then click **Insert Template** or paste your `export KEY=value` lines for the endpoint, token and models.
- **An existing service.** The app ships with its own Janus service. If you already run one with `just start`, the app connects to it. See [Deployment](docs/operations/20261031-deployment.md#macos_app).
- **The example.** `examples/calc/` must be copied outside the repository before use. As a Git repository with one commit, each run works in its own worktree and keeps a diff. Without Git, agents edit the directory in place; if another run is already working there, Janus warns you but does not stop you. Verify the result with `python3 -m unittest discover -s ~/calc`.

<details>
<summary><b>Build from source</b></summary>

You need the Rust toolchain and Cargo (edition 2024), Swift 6 (Xcode or the Command Line Tools), [just](https://github.com/casey/just), and Node.js 22.19 or later with its npm. The first use of an agent needs network access to download its ACP adapter.

```sh
just install   # build the web version, then the service (which embeds it), and install to ~/.janus/bin/janus
just start     # run as a service: starts automatically at login (macOS); just run runs it in the foreground
just mac       # run the app from source and connect it to this service
```

`just dmg` builds `Janus.app` and a DMG locally. For development, `just dev` starts the service from source. Running `just` without arguments lists every command.

The repository holds code only. Janus data, adapters, configuration and logs live in `~/.janus`; see [Deployment](docs/operations/20261031-deployment.md).

</details>

## Concepts

| Concept | What it means |
| --- | --- |
| Agent | A launchable coding agent (Codex, Claude Code or Pi) with its own configuration directory and credentials. |
| Employee | A digital employee: an agent bound to a name, avatar, responsibilities, instructions, model, reasoning effort and permission mode. The defaults are a team of five (lead, product, engineering, quality, marketing) plus an Old Friend and the Recruiter. |
| Lead agent | An employee with **Can Be Lead** turned on, bound to Codex or Claude Code. It drives the goal with `/goal`, delegates, checks the results and delivers. Loops are run by it too. |
| Collaborator agent | Any other employee on the team. It takes the subtasks the lead agent delegates. |
| Workspace | A local directory, a team of employees with one lead agent, and shared context that every run and Loop starts from. |
| Run | A goal submitted in a workspace, followed from creation through delivery and acceptance. |
| Subtasks and board | The work the lead agent delegates, each with an assignee, dependencies and acceptance criteria. Progress, blockers and questions go on the shared board. |
| Loop | A workspace's lead agent on a schedule, in your time zone. It dispatches runs and asks you questions, and both land in the inbox. |
| Inbox | Everything waiting on you across all workspaces. |
| Team memory | Notes agents keep in a workspace's runs for the runs after them. After a few delivered runs the lead agent merges duplicates and removes what is out of date; you can see each change and undo it. |
| Library | Skills and MCP servers, kept once and given to every employee. Import skills from a GitHub repository or a local folder, or write them in the app; add MCP servers with a form, pasted JSON, or one click from Recommended. |
| Chat | A one-to-one conversation with an Agent or a digital employee, outside any workspace. Without a project it works in a fresh directory that is deleted with the chat; with one it edits that folder directly, and deleting the chat leaves the folder as it is. |
| Phone access | Phones and browsers paired from the Mac with a QR code, using the web version. |
| Personal Agent | A personal agent (preview) that works for you alone and can pass your work on to the workspaces you allow. |

## Documentation

Engineering documentation starts at [docs/index.md](docs/index.md). It is written in Chinese.

| Area | Contents |
| --- | --- |
| [Architecture](docs/architecture/index.md) | Components and data flow, modules and startup order, storage layout, ACP adapter management, macOS app, web client |
| [Domains](docs/domains/index.md) | What the lead agent, collaborators and orchestrator each do, run lifecycle, goal mode and shared board, agents / employees / workspaces and permission modes, chats, Loops, team memory, resource library, personal agent |
| [Interfaces](docs/interfaces/index.md) | HTTP API, events, board MCP tools, ACP integration, configuration |
| [Operations](docs/operations/index.md) | Deployment, CI and releases, runbook, testing, security boundaries |
| [Decisions](docs/decisions/index.md) | Architecture decision records (ADRs) |
| [Research](docs/research/index.md) | Reports on external multi-agent and agent-team work, with takeaways for this project |
| [Review](docs/review/index.md) | Code review and audit reports |

Every release and what it changed, fixes included, is in the [changelog](CHANGELOG.md). Agents working in this repository should read [AGENTS.md](AGENTS.md) first (`CLAUDE.md` points to the same file).

The screenshots on this page show demonstration data in the real app.

## License

Janus is released under the [MIT License](LICENSE).
