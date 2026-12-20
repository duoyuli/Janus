//! What an approval option does, as ACP names it, and how Janus words it whatever the agent wrote.

use janus_base::lang::Lang;
use serde_json::Value;

janus_base::wire_enum! {
    /// What an approval option does, as ACP names it (`PermissionOptionKind`).
    pub enum PermissionKind {
        AllowOnce = "allow_once",
        AllowAlways = "allow_always",
        RejectOnce = "reject_once",
        RejectAlways = "reject_always",
    }
}

impl PermissionKind {
    /// The kind of an option as the agent sent it; none for one ACP does not name.
    pub fn of(option: &Value) -> Option<PermissionKind> {
        option["kind"].as_str().and_then(PermissionKind::parse)
    }

    pub fn allows(self) -> bool {
        matches!(self, PermissionKind::AllowOnce | PermissionKind::AllowAlways)
    }
}

impl PermissionKind {
    /// The option in the same words whatever the agent wrote.
    pub fn word(self, l: Lang) -> &'static str {
        match self {
            PermissionKind::AllowOnce => l.pick("允许一次", "Allow Once"),
            PermissionKind::AllowAlways => l.pick("始终允许", "Always Allow"),
            PermissionKind::RejectOnce => l.pick("拒绝", "Deny"),
            PermissionKind::RejectAlways => l.pick("始终拒绝", "Always Deny"),
        }
    }

    /// What the option does past this once: an "always" option's effect on what the agent asks
    /// next; none for the others.
    pub fn always_note(self, l: Lang) -> Option<&'static str> {
        match self {
            PermissionKind::AllowAlways => {
                Some(l.pick("之后同类操作不再询问", "Future operations of this kind will be allowed automatically"))
            }
            PermissionKind::RejectAlways => {
                Some(l.pick("之后同类操作直接拒绝", "Future operations of this kind will be denied automatically"))
            }
            PermissionKind::AllowOnce | PermissionKind::RejectOnce => None,
        }
    }
}
