BEGIN TRANSACTION;
CREATE TABLE runs (
  id TEXT PRIMARY KEY,
  goal TEXT NOT NULL,
  workdir TEXT NOT NULL,
  snapshot TEXT NOT NULL,
  status TEXT NOT NULL,
  created_at INTEGER NOT NULL
, origin TEXT NOT NULL DEFAULT 'user', loop_id TEXT, dispatch_key TEXT, source_url TEXT, lead_read_to INTEGER NOT NULL DEFAULT 0, title TEXT NOT NULL DEFAULT '', chat_id TEXT, folder_found TEXT);
CREATE TABLE attempts (
  run_id TEXT NOT NULL REFERENCES runs(id),
  subtask TEXT NOT NULL,
  n INTEGER NOT NULL,
  member TEXT NOT NULL,
  agent TEXT NOT NULL,
  session TEXT,
  workdir TEXT,
  status TEXT NOT NULL,
  error TEXT,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  PRIMARY KEY (run_id, subtask, n)
);
CREATE TABLE "outputs" (
  run_id TEXT NOT NULL REFERENCES runs(id),
  subtask TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  path TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE configs (
  kind TEXT NOT NULL,
  id TEXT NOT NULL,
  data TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (kind, id)
);
CREATE TABLE memories (
               id TEXT PRIMARY KEY,
               project TEXT NOT NULL,
               kind TEXT NOT NULL,
               title TEXT NOT NULL,
               hook TEXT NOT NULL,
               body TEXT NOT NULL,
               record_id TEXT,
               who TEXT NOT NULL,
               author TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             , refs TEXT NOT NULL DEFAULT '[]', external INTEGER NOT NULL DEFAULT 0, basis TEXT NOT NULL DEFAULT 'inferred');
CREATE TABLE memory_revisions (
           seq INTEGER PRIMARY KEY,
           memory_id TEXT NOT NULL,
           project TEXT NOT NULL,
           kind TEXT NOT NULL,
           title TEXT NOT NULL,
           hook TEXT NOT NULL,
           body TEXT NOT NULL,
           refs TEXT NOT NULL,
           external INTEGER NOT NULL,
           record_id TEXT,
           who TEXT NOT NULL,
           author TEXT NOT NULL,
           created_at INTEGER NOT NULL,
           written_at INTEGER NOT NULL,
           change TEXT NOT NULL,
           changed_at INTEGER NOT NULL,
           changed_in TEXT,
           reason TEXT NOT NULL,
           into_id TEXT
         , basis TEXT NOT NULL DEFAULT 'inferred');
CREATE TABLE "steward_items" (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, link TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '', place_kind TEXT NOT NULL DEFAULT 'whole', place TEXT NOT NULL DEFAULT '', UNIQUE (source, key));
CREATE TABLE "steward_activity" (
                 id TEXT PRIMARY KEY, kind TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, undone_at INTEGER);
CREATE TABLE "steward_notification_cursors" (
                 source TEXT PRIMARY KEY, delivered REAL NOT NULL, rec_id INTEGER NOT NULL, file INTEGER NOT NULL,
                 at INTEGER NOT NULL);
CREATE TABLE "steward_dispatches" (
                     id TEXT PRIMARY KEY, said TEXT NOT NULL, via TEXT NOT NULL, said_at INTEGER NOT NULL,
                     words TEXT NOT NULL, goal TEXT NOT NULL, state TEXT NOT NULL, code INTEGER, run_id TEXT,
                     created_at INTEGER NOT NULL, decided_at INTEGER, project TEXT NOT NULL DEFAULT '', who TEXT NOT NULL DEFAULT '', chat_sends INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL DEFAULT 'message', follow_up TEXT NOT NULL DEFAULT '', files TEXT NOT NULL DEFAULT '[]');
CREATE TABLE "steward_follow_ups" (
                 id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, closed_at INTEGER, created_at INTEGER NOT NULL,
                 project TEXT, page TEXT, run_id TEXT, closed_why TEXT, reminded_due INTEGER, state TEXT NOT NULL DEFAULT 'open', source TEXT NOT NULL DEFAULT 'steward', sent_to TEXT, consolidation TEXT, detail TEXT NOT NULL DEFAULT '');
CREATE TABLE "steward_citations" (
                 id TEXT PRIMARY KEY, item TEXT NOT NULL, source TEXT NOT NULL, title TEXT NOT NULL, quote TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE "steward_suggestions" (
                 id TEXT PRIMARY KEY, page TEXT NOT NULL, item TEXT, action TEXT NOT NULL, was TEXT NOT NULL,
                 text TEXT NOT NULL, why TEXT NOT NULL, refs TEXT NOT NULL, state TEXT NOT NULL,
                 created_at INTEGER NOT NULL, decided_at INTEGER);
CREATE TABLE steward_wiki_marks (page TEXT PRIMARY KEY, changed_at INTEGER NOT NULL, seen_at INTEGER);
CREATE TABLE steward_tidy_plans (
                   id TEXT PRIMARY KEY, source TEXT NOT NULL, path TEXT NOT NULL, title TEXT NOT NULL,
                   why TEXT NOT NULL, changes TEXT NOT NULL, state TEXT NOT NULL,
                   created_at INTEGER NOT NULL, decided_at INTEGER);
CREATE TABLE "steward_conversation" (
                   id INTEGER PRIMARY KEY CHECK (id = 1), since INTEGER NOT NULL, summary TEXT,
                   upto_at INTEGER, upto_id TEXT, summarized_at INTEGER);
CREATE TABLE steward_skips (
                   source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, reason TEXT NOT NULL,
                   at INTEGER NOT NULL, PRIMARY KEY (source, key));
CREATE TABLE solos (
           id TEXT PRIMARY KEY,
           kind TEXT NOT NULL,
           title TEXT NOT NULL,
           workdir TEXT NOT NULL,
           snapshot TEXT NOT NULL,
           status TEXT NOT NULL,
           created_at INTEGER NOT NULL
         , origin TEXT NOT NULL DEFAULT 'user', loop_id TEXT, dispatch_key TEXT, source_url TEXT, chat_id TEXT);
CREATE TABLE "events" (
           record_id TEXT NOT NULL,
           seq INTEGER NOT NULL,
           ts INTEGER NOT NULL,
           type TEXT NOT NULL,
           actor TEXT NOT NULL,
           to_member TEXT,
           subtask TEXT,
           attempt INTEGER,
           text TEXT NOT NULL,
           data TEXT,
           owner TEXT NOT NULL,
           PRIMARY KEY (record_id, seq)
         );
CREATE TABLE "commands" (
           record_id TEXT NOT NULL,
           command_id TEXT NOT NULL,
           result TEXT NOT NULL,
           created_at INTEGER NOT NULL,
           state TEXT NOT NULL DEFAULT 'done',
           PRIMARY KEY (record_id, command_id)
         );
CREATE VIRTUAL TABLE steward_items_terms USING fts5(
               id UNINDEXED, seen UNINDEXED, title, summary, body,
               tokenize = "unicode61 remove_diacritics 0 categories 'L* N* Co M*'"
             );
CREATE TABLE "inbox_marks" (
           key TEXT PRIMARY KEY,
           run TEXT NOT NULL,
           state TEXT NOT NULL,
           snoozed_until INTEGER
         );
CREATE TABLE employee_revisions (
       employee_id TEXT NOT NULL,
       version INTEGER NOT NULL,
       data TEXT NOT NULL,
       editor TEXT NOT NULL,
       reason TEXT NOT NULL,
       created_at INTEGER NOT NULL,
       PRIMARY KEY (employee_id, version)
     );
CREATE TABLE "steward_team_messages" (
               message TEXT NOT NULL, run_id TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
               n INTEGER NOT NULL, key TEXT, PRIMARY KEY (run_id, seq)
             );
CREATE TABLE steward_team_watch (id INTEGER PRIMARY KEY CHECK (id = 1), read_to INTEGER NOT NULL);
CREATE TABLE employee_tidy (
       n INTEGER PRIMARY KEY AUTOINCREMENT,
       change TEXT NOT NULL,
       why TEXT NOT NULL,
       chat TEXT NOT NULL,
       created_at INTEGER NOT NULL
     );
CREATE TABLE "steward_messages" (
           n INTEGER PRIMARY KEY AUTOINCREMENT,
           id TEXT NOT NULL UNIQUE,
           kind TEXT NOT NULL,
           text TEXT NOT NULL,
           at INTEGER NOT NULL,
           via TEXT NOT NULL DEFAULT 'app',
           images TEXT NOT NULL DEFAULT '[]',
           looked TEXT NOT NULL DEFAULT '[]',
           pages TEXT NOT NULL DEFAULT '[]'
         , calls TEXT NOT NULL DEFAULT '[]', seen INTEGER NOT NULL DEFAULT 1, files TEXT NOT NULL DEFAULT '[]', forwarded TEXT, note TEXT NOT NULL DEFAULT '');
CREATE TABLE steward_troubles (
                   kind TEXT NOT NULL, subject TEXT NOT NULL, part TEXT NOT NULL, since INTEGER NOT NULL,
                   told_at INTEGER, message TEXT, until INTEGER, PRIMARY KEY (kind, subject, part));
CREATE TABLE steward_routines (
                   n INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, trigger TEXT NOT NULL,
                   look TEXT NOT NULL, deliver TEXT NOT NULL, state TEXT NOT NULL, replaces INTEGER,
                   said TEXT NOT NULL, via TEXT NOT NULL, created_at INTEGER NOT NULL, decided_at INTEGER,
                   since INTEGER NOT NULL);
CREATE TABLE steward_routine_runs (
                   id TEXT PRIMARY KEY, routine INTEGER NOT NULL, slot INTEGER, at INTEGER NOT NULL,
                   made_up INTEGER NOT NULL, ended_at INTEGER, outcome TEXT, words TEXT NOT NULL DEFAULT '',
                   until INTEGER, seen INTEGER NOT NULL DEFAULT 1, items TEXT NOT NULL DEFAULT '[]');
CREATE TABLE request_numbers (
           place TEXT NOT NULL, n INTEGER NOT NULL, record_id TEXT NOT NULL, key TEXT NOT NULL,
           PRIMARY KEY (place, n), UNIQUE (place, record_id, key));
CREATE TABLE steward_channels (
                 channel TEXT PRIMARY KEY, id TEXT NOT NULL, bot_id TEXT NOT NULL, bot_name TEXT NOT NULL DEFAULT '',
                 user_id TEXT NOT NULL, user_name TEXT NOT NULL DEFAULT '', base_url TEXT NOT NULL,
                 protocol TEXT NOT NULL, consented_at INTEGER NOT NULL, connected_at INTEGER NOT NULL,
                 cursor TEXT NOT NULL, last_in INTEGER, lapse TEXT, lapsed_at INTEGER);
CREATE TABLE steward_channel_seen (
                 channel TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (channel, id));
CREATE TABLE steward_outbox (
                 message TEXT PRIMARY KEY, channel TEXT NOT NULL, kind TEXT NOT NULL, reply TEXT,
                 outcome TEXT NOT NULL, at INTEGER NOT NULL, sent_as TEXT);
CREATE TABLE steward_sent_files (
         id TEXT PRIMARY KEY, asked TEXT NOT NULL, channel TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL,
         path TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX runs_loop ON runs (loop_id) WHERE loop_id IS NOT NULL;
CREATE INDEX memory_revisions_memory ON memory_revisions (memory_id, seq);
CREATE INDEX memory_revisions_changed_in ON memory_revisions (changed_in);
CREATE INDEX runs_queue ON runs (status, created_at, id);
CREATE INDEX steward_items_at ON steward_items (at);
CREATE INDEX steward_suggestions_open ON steward_suggestions (state, created_at);
CREATE INDEX steward_tidy_plans_open ON steward_tidy_plans (state, created_at);
CREATE INDEX steward_skips_at ON steward_skips (at);
CREATE INDEX steward_dispatches_run_id ON steward_dispatches (run_id);
CREATE INDEX steward_activity_at ON steward_activity (at);
CREATE INDEX solos_listed ON solos (kind, created_at, id);
CREATE INDEX events_type_ts ON events (type, ts);
CREATE INDEX runs_listed ON runs (created_at, id);
CREATE INDEX inbox_marks_run ON inbox_marks (run);
CREATE UNIQUE INDEX steward_follow_ups_consolidation
           ON steward_follow_ups (consolidation) WHERE consolidation IS NOT NULL;
CREATE INDEX steward_team_messages_message ON steward_team_messages (message);
CREATE INDEX memories_project ON memories (project, updated_at);
CREATE INDEX memory_revisions_project ON memory_revisions (project, change);
CREATE INDEX solos_loop ON solos (loop_id, created_at) WHERE loop_id IS NOT NULL;
CREATE UNIQUE INDEX runs_dispatch_key
               ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;
CREATE UNIQUE INDEX solos_dispatch_key
               ON solos (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;
CREATE INDEX steward_messages_at ON steward_messages (at);
CREATE INDEX steward_routine_runs_at ON steward_routine_runs (routine, at);
CREATE INDEX runs_heads
           ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status, chat_id);
CREATE INDEX solos_heads
           ON solos (kind, CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status, chat_id);
CREATE INDEX runs_chat ON runs (chat_id) WHERE chat_id IS NOT NULL;
CREATE INDEX solos_chat ON solos (chat_id) WHERE chat_id IS NOT NULL;
CREATE INDEX steward_outbox_channel ON steward_outbox (channel, kind, outcome);
CREATE INDEX steward_sent_files_asked ON steward_sent_files (asked);
INSERT INTO "steward_conversation" VALUES(1,1767225600000,NULL,NULL,NULL,NULL);
INSERT INTO "steward_team_watch" VALUES(1,1767225600000);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('steward_messages',0);
PRAGMA user_version = 182;
COMMIT;
