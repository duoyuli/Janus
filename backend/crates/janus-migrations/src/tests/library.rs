//! Upgrades of what records got from the library.

use super::*;
use janus_base::testkit::{resolved_dir, write};
use rusqlite::params;

/// A bundle's `SKILL.md`, as `janus-library` writes it into the folder `at`, for a large library.
fn catalog(at: &Path, name: &str) -> String {
    let at = at.written();
    let sep = std::path::MAIN_SEPARATOR;
    format!(
        "---\nname: {name}\ndescription: d\n---\n\n`{at}{sep}.skills{sep}<名字>{sep}SKILL.md`\n\ngrep -i x {at}{sep}catalog.txt\n"
    )
}

/// Version 181 gives the folder of a bundle that lists its skills its new name, in the records of
/// every kind and as every agent has it: no folder of the old name is left for a session to see, what
/// is in it is as it was, and every path recorded to it, by Janus and by the agents, leads there. A
/// name that only looks like it stays, and so do words people said. Cut short, it is finished the next
/// time; done, it changes nothing.
#[test]
fn a_bundles_catalog_takes_the_name_of_the_router() {
    let home = resolved_dir("migrate-skill-router");
    let layout = Layout::new(&home);
    drop(crate::open(&layout, default_employees()).unwrap());
    let data = |rel: &str| home.join("data").at(rel);
    let bundles = [
        "goals/r1/bundle/lead/.agents/skills",
        "goals/r1/bundle/m1/skills",
        "goals/r1/bundle/m1.before/skills",
        "chats/c1/bundle/lead/skills",
        "loops/l1/bundle/lead/skills",
        "memory-consolidations/k1/bundle/lead/.agents/skills",
    ];
    for bundle in bundles {
        let old = data(bundle).join("janus-skills");
        write(&old.join("SKILL.md"), &catalog(&old, "janus-skills"));
        write(&old.join("catalog.txt"), "pdf\tabout janus-skills\n");
        write(&old.at(".skills/pdf/SKILL.md"), "---\nname: pdf\n---\nlike janus-skills");
    }
    // A record without one, and a stray file.
    write(&data("chats/c2/attachments/a.png"), "");
    write(&data("chats/stray"), "");

    let skill = |router: &str| data(bundles[3]).join(router).at(".skills/pdf/SKILL.md").written();
    let (was, is) = (skill("janus-skills"), skill("janus-skill-router"));
    let transcript = |path: &str| {
        let call = json!({ "file_path": path }).to_string();
        format!("{}\n{}\n", json!({ "input": { "file_path": path } }), json!({ "arguments": call }))
    };
    let session = data("agents/claude/config/projects/-w/s1.jsonl");
    write(&session, &transcript(&was));
    let theirs = "/w/skills/janus-skills/SKILL.md, /b/bundle/lead/skills/janus-skills-of-mine and janus-skills";
    write(&data("agents/claude/config/theirs.md"), theirs);

    let commands = |name: &str| json!({ "commands": [{ "name": format!("janus:{name}"), "description": "d" }] });
    let mut conn = Connection::open(layout.db()).unwrap();
    rewind(&conn, 180);
    for (seq, kind, text, data) in [
        (1, "tool.call", was.as_str(), json!({ "path": was })),
        (2, "message.user", theirs, json!({})),
        (3, "session.commands", "可用命令 1 个", commands("janus-skills")),
    ] {
        conn.execute(
            "INSERT INTO events (record_id, owner, seq, ts, type, actor, text, data) VALUES ('c1', 'solo', ?1, 0, ?2, 'lead', ?3, ?4)",
            params![seq, kind, text, data.to_string()],
        )
        .unwrap();
    }
    let event = |conn: &Connection, seq: u32| -> (String, Value) {
        conn.query_row("SELECT text, data FROM events WHERE seq = ?1", [seq], |r| {
            Ok((r.get(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap()))
        })
        .unwrap()
    };
    let step = crate::relocate::skill_router::the_skill_catalog_is_a_router;

    // A dry run says what the database would change, and moves nothing.
    let tx = conn.transaction().unwrap();
    assert_eq!(step(&tx, None).unwrap(), 3);
    drop(tx);
    assert!(data(bundles[0]).join("janus-skills").is_dir());

    // One folder moved before Janus stopped.
    std::fs::rename(data(bundles[1]).join("janus-skills"), data(bundles[1]).join("janus-skill-router")).unwrap();
    drop(crate::open(&layout, default_employees()).unwrap());

    for bundle in bundles {
        let now = data(bundle).join("janus-skill-router");
        assert_eq!(files(&data(bundle), &data(bundle)).len(), 3, "{bundle}: only the new one");
        let read = |rel: &str| std::fs::read_to_string(now.at(rel)).unwrap();
        assert_eq!(read("SKILL.md"), catalog(&now, "janus-skill-router"));
        assert_eq!(read("catalog.txt"), "pdf\tabout janus-skills\n");
        assert_eq!(read(".skills/pdf/SKILL.md"), "---\nname: pdf\n---\nlike janus-skills");
    }
    assert!(Path::new(&is).is_file());
    assert_eq!(std::fs::read_to_string(&session).unwrap(), transcript(&is));
    assert_eq!(std::fs::read_to_string(data("agents/claude/config/theirs.md")).unwrap(), theirs);
    assert_eq!(event(&conn, 1), (is.clone(), json!({ "path": is })));
    assert_eq!(event(&conn, 2), (theirs.into(), json!({})));
    assert_eq!(event(&conn, 3).1, commands("janus-skill-router"));

    let tx = conn.transaction().unwrap();
    assert_eq!(step(&tx, Some(&home)).unwrap(), 0, "again, it changes nothing");
}
