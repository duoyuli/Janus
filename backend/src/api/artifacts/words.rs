//! What an artifact's frame says, in the record's language. The frame puts a number in place of `{n}`; `agent` is what
//! the one who reads the comments is called.

use janus_base::here;
use janus_base::lang::Lang;
use janus_base::tr;
use serde_json::{Map, Value};

const WORDS: &[(&str, &str, &str)] = &[
    ("bar", "页面工具", "Page tools"),
    ("comment", "添加评论", "Add comments"),
    ("commenting", "停止添加评论", "Stop adding comments"),
    (
        "commentHint",
        "点一处，或拖出一块区域写评论。按 Esc 退出。",
        "Click a spot or drag out an area to comment. Press Esc to stop.",
    ),
    ("comments", "评论", "Comments"),
    ("versions", "版本", "Versions"),
    ("devices", "在别的设备上打开", "Open on another device"),
    ("more", "更多", "More"),
    ("hide", "收起工具条", "Hide the bar"),
    ("show", "展开工具条", "Show the bar"),
    ("close", "关闭", "Close"),
    ("open", "未解决", "Open"),
    ("resolved", "已解决", "Resolved"),
    ("search", "搜索评论", "Search comments"),
    ("everyone", "所有人", "Everyone"),
    ("you", "你", "You"),
    (
        "noneOpen",
        "没有未解决的评论。点「添加评论」，在页面上选一处写。",
        "No open comments. Choose Add comments and pick a spot on the page.",
    ),
    ("noneResolved", "还没有解决的评论。", "Nothing resolved yet."),
    ("noneFound", "没有符合的评论。", "No comments match."),
    ("whole", "评论整个页面", "Comment on the whole page"),
    ("wholePage", "整个页面", "The whole page"),
    ("area", "框出的区域", "An area"),
    ("form", "表单", "Form"),
    ("otherVersions", "其他版本（{n}）", "Other versions ({n})"),
    ("write", "写评论…", "Add a comment…"),
    ("reply", "回复…", "Reply…"),
    ("keep", "评论", "Comment"),
    ("keepReply", "回复", "Reply"),
    ("sending", "正在发送…", "Sending…"),
    ("notSent", "没发出去：", "Not sent: "),
    ("unsent", "未发送", "Not sent"),
    ("again", "再发一次", "Send again"),
    ("resolve", "标为已解决", "Mark as resolved"),
    ("reopen", "重新打开", "Open again"),
    ("edit", "编辑", "Edit"),
    ("edited", "已编辑", "Edited"),
    ("save", "保存", "Save"),
    ("cancel", "取消", "Cancel"),
    ("delete", "删除", "Delete"),
    ("deleteSure", "确定删除？", "Delete it?"),
    ("discard", "不要了", "Discard"),
    ("gone", "这一版里找不到原来的位置", "Its spot is not in this version"),
    (
        "failed",
        "没能完成，确认 Janus 开着，再试一次。",
        "That didn't work. Make sure Janus is running, then try again.",
    ),
    ("appearance", "外观", "Appearance"),
    ("system", "跟随系统", "System"),
    ("light", "浅色", "Light"),
    ("dark", "深色", "Dark"),
    ("width", "视口宽度", "Viewport width"),
    ("full", "全宽", "Full"),
    ("source", "查看源代码", "View source"),
    ("compare", "对比两个版本", "Compare versions"),
    ("find", "页面内查找", "Find in page"),
    ("exportHtml", "导出 HTML", "Export HTML"),
    ("exportZip", "导出 ZIP", "Export ZIP"),
    ("print", "打印", "Print"),
    ("latest", "最新", "Latest"),
    ("older", "看最新版", "View latest"),
    ("from", "从", "From"),
    ("to", "到", "To"),
    ("previous", "上一个", "Previous"),
    ("next", "下一个", "Next"),
    ("diff", "对比", "Compare"),
    ("replies", "{n} 条回复", "{n} replies"),
    ("updated", "已更新到 v{n}", "Updated to v{n}"),
    ("noMatch", "没找到", "No matches"),
    ("copy", "复制", "Copy"),
    ("copyLink", "复制链接", "Copy link"),
    ("copied", "已复制", "Copied"),
    ("notice", "页面里的脚本会运行，也可能访问网络。", "The page's scripts run, and may reach the network."),
];

pub(super) fn of(agent: &str, lang: Lang) -> Value {
    let named = [
        ("agent", agent.to_string()),
        ("send", tr!(lang, "发给 {agent}", "Send to {agent}")),
        ("sendAll", tr!(lang, "发给 {agent}（{{n}}）", "Send to {agent} ({{n}})")),
        ("sent", tr!(lang, "已发给 {agent}", "Sent to {agent}")),
        ("answered", tr!(lang, "{agent} 回答了 {{n}} 条评论", "{agent} answered {{n}} comment(s)")),
        (
            "formKept",
            tr!(lang, "表单已填好，在评论里发给 {agent}", "The form is filled in. Send it to {agent} from Comments"),
        ),
        (
            "formNotKept",
            here!(
                lang,
                "表单没有发出去。要填写，在装着 Janus 的 Mac 上打开这一页。",
                "The form was not sent. To fill it in, open this page on the Mac that runs Janus."
            ),
        ),
    ];
    let words = WORDS.iter().map(|(key, zh, en)| (key.to_string(), Value::from(lang.pick(zh, en))));
    Value::Object(words.chain(named.map(|(key, said)| (key.to_string(), Value::from(said)))).collect::<Map<_, _>>())
}
