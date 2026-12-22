"""Who the service answers: this Mac's own programs, by the local token
(docs/operations/20261206-security_network.md#local_token)."""

from lib import ApiError, http
from scenarios import scenario


def refused(fn):
    try:
        fn()
    except ApiError as e:
        return e.code
    return 200


@scenario("access")
def access(ctx, c):
    """谁能用接口：带本机令牌的应用读得到收件箱和管家；不带令牌的程序（Agent 直接 curl）和浏览器里的网页都读不到，网页带着令牌也不行；接口以外的路径什么都没有"""
    private = ("/api/inbox", "/api/steward", "/api/host-env", "/api/setup")
    c(all(ctx.api("GET", p) is not None for p in private), "本机应用读得到收件箱、管家、本机环境和设置")
    bare = [refused(lambda p=p: http(ctx.addr, "GET", p, local=False)) for p in private]
    c(bare == [401] * len(private), f"不带令牌的程序都被拒绝（{bare}）")
    page = {"Origin": f"http://{ctx.addr}", "Sec-Fetch-Site": "same-origin"}
    asked = [refused(lambda p=p: http(ctx.addr, "GET", p, headers=page)) for p in private]
    c(asked == [401] * len(private), f"浏览器里的网页带着令牌也被拒绝（{asked}）")
    gone = [refused(lambda p=p: http(ctx.addr, "GET", p, local=False)) for p in ("/", "/pair/abc", "/runs/r1")]
    c(gone == [404] * 3, f"接口以外的路径什么都没有（{gone}）")
