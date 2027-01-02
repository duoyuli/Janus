//! A request that never got an answer: no network, a name that does not resolve, a proxy in the
//! way, a certificate the Mac does not trust, a server that took too long.

use super::{Problem, says};
use crate::here;
use crate::lang::Lang;
use crate::tr;

/// What a failure to reach `what` ("GitHub", "the model"; none for "the server") comes down to,
/// when `raw` is one; the title says what could not be reached, the fix where to look.
pub fn reach(raw: &str, what: Option<&str>, l: Lang) -> Option<Problem> {
    let what = what.map_or_else(|| l.pick("服务器", "the server").to_string(), str::to_string);
    let p = if says(
        raw,
        &["certificate", "self signed", "self-signed", "unable to get local issuer", "tls handshake", "ssl"],
    ) {
        Problem::user(
            tr!(l, "和{what}的加密连接没有建立起来", "Could not set up a secure connection to {what}"),
            l.pick(
                "证书没有通过校验，常见于公司网络或代理在检查 HTTPS 流量。换一个网络试试，或请管理员把这个地址放行。",
                "Its certificate did not check out, which usually means a company network or proxy is inspecting HTTPS. Try another network, or ask your admin to allow this address.",
            ),
        )
    } else if says(raw, &["proxy"]) {
        Problem::user(
            tr!(l, "代理连不上，没能连到{what}", "The proxy could not be reached, so {what} could not be either"),
            here!(
                l,
                "确认代理软件在运行；不用代理的话，把系统设置 › 网络里的代理关掉。",
                "Make sure the proxy app is running; if you don't use one, turn the proxy off in System Settings › Network.",
            ),
        )
    } else if says(
        raw,
        &[
            "dns error",
            "failed to lookup address",
            "enotfound",
            "could not resolve host",
            "nodename nor servname",
            "name or service not known",
            "getaddrinfo",
        ],
    ) {
        Problem::user(
            tr!(l, "找不到{what}的地址", "Could not find {what}'s address"),
            l.pick(
                "检查网络是否连着、地址有没有拼错；用代理或 VPN 的话，确认它在运行。",
                "Check that you're online and the address is spelled right; if you use a proxy or VPN, make sure it's running.",
            ),
        )
        .may_pass()
    } else if says(raw, &["timed out", "timeout", "etimedout", "deadline has elapsed", "超时"]) {
        Problem::wait(
            tr!(l, "{what}太久没有回应", "{what} took too long to answer"),
            l.pick(
                "可能是网络慢或对方繁忙，稍后再试；一直这样就检查网络和代理。",
                "The network may be slow or the service busy. Try again later; if it keeps happening, check the network and any proxy.",
            ),
        )
    } else if says(raw, &["connection refused", "econnrefused"]) {
        Problem::user(
            tr!(l, "{what}拒绝了连接", "{what} refused the connection"),
            l.pick(
                "地址或端口可能不对，或者对方的服务没在运行。核对地址后再试。",
                "The address or port may be wrong, or the service is not running. Check the address and try again.",
            ),
        )
        .may_pass()
    } else if says(
        raw,
        &[
            "network is unreachable",
            "no route to host",
            "not connected to the internet",
            "connection reset",
            "econnreset",
            "error sending request",
            "connection error",
            "fetch failed",
            "connect error",
            // curl, as git tells of it.
            "could not connect to server",
            "couldn't connect to server",
            "broken pipe",
        ],
    ) {
        Problem::user(
            tr!(l, "连不上{what}", "Could not reach {what}"),
            l.pick(
                "检查网络是否连着；用代理或 VPN 的话，确认它在运行，再重试。",
                "Check that you're online; if you use a proxy or VPN, make sure it's running, then try again.",
            ),
        )
        .may_pass()
    } else {
        return None;
    };
    Some(p.detail(raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::Owner;

    #[test]
    fn each_way_a_request_goes_unanswered_says_where_to_look() {
        let dns = "error sending request for url (https://api.github.com/user): client error (Connect): dns error: failed to lookup address information: nodename nor servname provided, or not known";
        let p = reach(dns, Some("GitHub"), Lang::Zh).unwrap();
        assert_eq!(p.title, "找不到 GitHub 的地址");
        assert!(p.detail.contains("dns error"));
        let tls = "error sending request: invalid peer certificate: UnknownIssuer";
        assert!(reach(tls, None, Lang::Zh).unwrap().fix.contains("证书"));
        assert_eq!(reach("operation timed out", None, Lang::En).unwrap().owner, Owner::Wait);
        // A network that is down comes back by itself; a certificate does not.
        for raw in [dns, "operation timed out", "Connection refused (os error 61)", "fetch failed"] {
            assert!(reach(raw, None, Lang::Zh).unwrap().may_pass, "{raw}");
        }
        assert!(!reach(tls, None, Lang::Zh).unwrap().may_pass);
        assert!(reach("Connection refused (os error 61)", None, Lang::Zh).unwrap().title.contains("拒绝"));
        assert!(
            reach("tunnel error: unsuccessful; proxy connect failed", None, Lang::Zh)
                .unwrap()
                .title
                .starts_with("代理")
        );
        assert!(reach("fetch failed", Some("模型接口"), Lang::Zh).unwrap().title == "连不上模型接口");
        let git = "fatal: unable to access 'https://github.com/a/b.git/': Failed to connect to github.com port 443 after 75003 ms: Couldn't connect to server";
        for raw in [git, &git.replace("Couldn't", "Could not")] {
            assert_eq!(reach(raw, Some("GitHub"), Lang::Zh).unwrap().title, "连不上 GitHub", "{raw}");
        }
        assert!(reach("目标不能为空", None, Lang::Zh).is_none());
    }
}
