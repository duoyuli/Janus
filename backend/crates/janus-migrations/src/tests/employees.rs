//! Upgrades of the default digital employees: their ids, names, groups and who proposes employees.

use super::*;

/// Digital employees are listed by group: the default ones join the group they ship in, the
/// person's own start in none.
#[test]
fn default_roles_join_their_groups() {
    let path = old_database("groups");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, group) in [("zhang-yiming", "产品研发"), ("lei-jun", "产品研发"), ("rmwm60uas", ""), ("recruiter", "对话")]
    {
        assert_eq!(config(&conn, "employee", id)["group"], group, "{id}");
    }
    assert_eq!(config(&conn, "employee", "recruiter")["seed"]["id"], "recruiter", "招聘顾问 arrives as a default role");
}
