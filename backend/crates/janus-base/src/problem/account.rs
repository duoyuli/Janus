//! An account Janus signs in to for the person (GitHub, a mail box, Notion, WeChat) that refused
//! or could not be reached: sign in again, make an app password, grant a missing permission.

use super::{Place, Problem, Target, net, says, status};
use crate::lang::Lang;
use crate::tr;

const APP_PASSWORDS: &str = "https://myaccount.google.com/apppasswords";

/// The sign-in to `service` is gone or was refused: connect it again where it was connected.
pub fn signed_out(service: &str, place: Place, item: Option<&str>, l: Lang) -> Problem {
    Problem::user(
        tr!(l, "{service} 的登录失效了", "{service}'s sign-in has expired"),
        tr!(
            l,
            "到「信息源」打开 {service}，点「重新连接」再登录一次。",
            "Open {service} in Sources and choose Reconnect to sign in again."
        ),
    )
    .open(l.pick("去重新连接", "Reconnect"), place, item)
}

/// `service` answered but would not give what was asked: a permission or a plan's limit.
pub fn limited(service: &str, place: Place, item: Option<&str>, l: Lang) -> Problem {
    Problem::user(
        tr!(l, "{service} 没有给出要的内容", "{service} wouldn't give what was asked"),
        tr!(
            l,
            "可能是授权时少勾了权限，或账户的套餐不含这项。重新连接时把权限勾全；还不行就看 {service} 账户的设置。",
            "A permission may have been left out when signing in, or the account's plan doesn't include it. Reconnect and grant every permission; if it still fails, check the {service} account's settings."
        ),
    )
    .open(l.pick("去重新连接", "Reconnect"), place, item)
}

/// The mail server refused the address and password: it wants an app password.
pub fn mail_refused(service: &str, l: Lang) -> Problem {
    Problem::user(
        tr!(l, "{service} 不接受这个邮箱和密码", "{service} didn't accept this address and password"),
        l.pick(
            "这里要填 16 位的应用专用密码，不是邮箱的登录密码。Gmail 在 Google 账户 › 安全性 › 应用专用密码里生成（要先开两步验证）。",
            "This needs the 16-letter app password, not the mailbox's sign-in password. For Gmail, make one in Google Account › Security › App passwords (two-step verification must be on).",
        ),
    )
    .action(l.pick("生成 Gmail 应用专用密码", "Make a Gmail app password"), Target::Link { url: APP_PASSWORDS.into() })
}

/// What `raw`, an error signing in to or reading `service`, comes down to; none when it is none
/// of the known ones.
pub fn failed(raw: &str, service: &str, l: Lang) -> Option<Problem> {
    let p = if says(
        raw,
        &[
            "application-specific password required",
            "app password",
            "username and password not accepted",
            "authenticationfailed",
            "invalid credentials",
            "login failed",
            "[auth]",
        ],
    ) {
        mail_refused(service, l)
    } else if says(
        raw,
        &["imap access is disabled", "imap is disabled", "please log in via your web browser", "web login required"],
    ) {
        Problem::user(
            tr!(l, "{service} 没有开 IMAP", "{service} has IMAP turned off"),
            l.pick(
                "在邮箱网页版的设置里打开 IMAP（Gmail：设置 › 转发和 POP/IMAP），再回来重试。",
                "Turn on IMAP in the mailbox's web settings (Gmail: Settings › Forwarding and POP/IMAP), then try again.",
            ),
        )
    } else if says(raw, &["access_denied", "user denied", "authorization was denied"]) {
        Problem::user(
            tr!(l, "在 {service} 的授权页没有点「允许」", "Access wasn't allowed on {service}'s sign-in page"),
            l.pick("重新连接，在授权页点「允许」。", "Connect again and allow access on the sign-in page."),
        )
    } else if says(
        raw,
        &[
            "bad credentials",
            "invalid_grant",
            "invalid_token",
            "token expired",
            "token has been expired",
            "revoked",
            "session expired",
            "unauthorized",
        ],
    ) || status(raw) == Some(401)
    {
        Problem::user(
            tr!(l, "{service} 的登录失效了", "{service}'s sign-in has expired"),
            l.pick("重新连接，再登录一次。", "Connect again and sign in once more."),
        )
    } else if says(raw, &["rate limit", "too many requests", "secondary rate"]) || status(raw) == Some(429) {
        Problem::wait(
            tr!(l, "{service} 限制了请求次数", "{service} is limiting requests"),
            l.pick("过一会儿会自动再试，不用做什么。", "Janus tries again in a while; nothing to do."),
        )
    } else {
        net::reach(raw, Some(service), l)?
    };
    Some(p.detail(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_s_refusal_says_how_to_sign_in_again() {
        let gmail = "a NO response: [AUTHENTICATIONFAILED] Invalid credentials (Failure)";
        let p = failed(gmail, "Gmail", Lang::Zh).unwrap();
        assert!(p.fix.contains("应用专用密码") && p.actions[0].to == Target::Link { url: APP_PASSWORDS.into() });
        assert!(
            failed("NO [ALERT] Please log in via your web browser", "Gmail", Lang::Zh).unwrap().title.contains("IMAP")
        );
        assert!(failed("401 {\"message\":\"Bad credentials\"}", "GitHub", Lang::En).unwrap().title.contains("expired"));
        assert!(failed("OAuth error: access_denied", "Notion", Lang::Zh).unwrap().fix.contains("允许"));
        assert!(failed("dns error: failed to lookup address", "GitHub", Lang::Zh).unwrap().title.contains("地址"));
        assert!(failed("工具 x 没有标只读", "GitHub", Lang::Zh).is_none());
        let p = signed_out("GitHub", Place::StewardSources, Some("s1"), Lang::Zh);
        assert_eq!(p.actions[0].to, Target::Open { place: Place::StewardSources, item: Some("s1".into()) });
    }
}
