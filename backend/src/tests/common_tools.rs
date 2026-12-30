//! Tools of one name are one tool in every role's hands (`janus_model::tools::common`): the same
//! parameters, and what is said of them to everyone. Each role lists its tools in its own package, so
//! they are compared here, where all of them can be seen.

use janus_agents::kinds::BoardWait;
use janus_base::lang::Lang;
use janus_model::tools::common::CommonTool;
use janus_model::tools::{ChatMay, Dispatches, Toolset};
use serde_json::Value;

/// The tools that still go by one of these names and are not the common one yet, by role. Take a line
/// out as its role changes over; one that no longer holds fails the test.
const NOT_YET: &[(&str, &str)] =
    &[("steward", "dispatch"), ("liaison", "dispatch"), ("liaison", "stop"), ("loop", "dispatch"), ("member", "ask")];

/// Every role's tools, as `tools/list` has them.
fn roles(lang: Lang) -> Vec<(&'static str, Vec<Value>)> {
    let team = |set| janus_runs::board::definitions(set, lang, 4, &BoardWait::SHORT);
    let solo = |set| janus_solos::tools::definitions(set, lang);
    vec![
        ("steward", janus_steward::testkit::tools(lang)),
        ("liaison", solo(Toolset::Chat(ChatMay { propose: false, dispatch: true }))),
        ("loop", solo(Toolset::Loop(Dispatches::Runs))),
        ("lead", team(Toolset::Lead)),
        ("member", team(Toolset::Member)),
        ("critic", team(Toolset::Critic)),
    ]
}

#[test]
fn tools_of_one_name_are_one_tool() {
    let mut differ = vec![];
    for lang in [Lang::Zh, Lang::En] {
        for (role, tools) in roles(lang) {
            assert!(!tools.is_empty(), "{role}");
            for tool in tools {
                let Some(common) = CommonTool::parse(tool["name"].as_str().unwrap()) else { continue };
                // The steward's are listed in its model's own form.
                let schema = tool.get("inputSchema").unwrap_or(&tool["parameters"]);
                let said = tool["description"].as_str().unwrap();
                if *schema != common.parameters(lang) || !said.starts_with(&common.describe(("", ""), lang)) {
                    differ.push((role, common.as_str()));
                }
            }
        }
    }
    differ.sort_unstable();
    differ.dedup();
    let mut not_yet = NOT_YET.to_vec();
    not_yet.sort_unstable();
    assert_eq!(differ, not_yet, "定义写在 janus_model::tools::common，角色只补自己的几句");
}
