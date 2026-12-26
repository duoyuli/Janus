# This is Janus's folder

Everything Janus keeps is here. To back it up, quit Janus, then copy the `data` folder.

| Name | What is in it | Can it be deleted? |
| --- | --- | --- |
| `data` | Your projects, tasks and chats, digital employees, settings and sign-ins | **No.** It cannot be recovered |
| `work` | The folders agents work in, which may hold changes not delivered yet | Not by hand. Deleting a task or chat in Janus deletes its folder too |
| `cache` | Downloaded programs, and the version of Janus from before the last update | Yes, after quitting Janus. What is needed is downloaded again |
| `tmp` | Temporary files | Leave it. Janus empties it each time it starts |
| `logs` | Logs, for finding out what went wrong | Yes |
| `backups` | The database as it was before upgrades, the latest 2 copies | Yes, once the new version works for you |

Some computers also have `config.toml` (settings written by hand; keep it), `bin` (Janus installed from source) and `janus.pid` (marks that Janus is running; leave it).

## Backing up and restoring

- If tasks are unfinished, copy `work` as well.
- To restore, quit Janus, then put the copied folders back where they were.
- `data` holds your sign-ins. Do not send it to anyone or put it anywhere public.

Janus writes this file and updates it with each version and language change, so notes added here are lost.
