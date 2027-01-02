// 三个聊天应用里的示意对话。Janus 按模板发出的话（派出、提问、审批、回复、按钮）照服务端的原文写：
// projects/messages.rs、projects/approval.rs、projects/drafts.rs 和 channels/buttons.rs，都在 janus-steward 里。
// 那里改了，这里跟着改。其余是管家自己写的回答，只写它做得到的事。

const WORDS = {
  wechat: {
    zh: {
      name: "微信", does: "派活，收结果", tag: "AI", entry: "发消息",
      said: [
        { when: "今天 09:12" },
        { me: "把登录页的报错修一下，用户说手机上点登录没反应" },
        { text: ["这是 storefront 的事。草稿 1 写好了，交给项目主控：修复手机端登录无响应。你回「派1」就开工。"] },
        { me: "派1" },
        { text: ["已派出草稿 1：交给 storefront 项目的主控。"] },
        { when: "今天 10:05" },
        { text: [
          "「storefront」项目的主控 · 回复 · 修复手机端登录无响应",
          "修好了，已经合并。登录后的跳转地址写错了，改了 3 个文件，补了两条测试。",
          "全文在 Mac 上的对话里。",
        ] },
        { me: "好。其他项目现在怎样？" },
        { text: ["ledger 在做发票导出，接口写好了，正在挑错。handbook 的失效链接昨晚修完，已经合并。"] },
      ],
    },
    en: {
      name: "WeChat", does: "Hand out work, get the result", tag: "AI", entry: "Message",
      said: [
        { when: "Today 09:12" },
        { me: "Fix the login page error, people say tapping Log In on a phone does nothing" },
        { text: ["That's in storefront. Draft 1 is ready for its hub: fix Log In on phones. Reply \"dispatch 1\" and it starts."] },
        { me: "dispatch 1" },
        { text: ["Draft 1 dispatched: To storefront's hub."] },
        { when: "Today 10:05" },
        { text: [
          "The hub of the storefront project · Replied · Fix Log In on phones",
          "Fixed and merged: the redirect after sign-in was wrong. Two tests added.",
          "The whole reply is in the chat on the Mac.",
        ] },
        { me: "Good. How are the others?" },
        { text: ["ledger: the invoice export is being critiqued. handbook: broken links fixed and merged last night."] },
      ],
    },
  },

  feishu: {
    zh: {
      name: "飞书", does: "点按钮拍板", tag: "机器人", entry: "发送给 Janus",
      said: [
        { when: "今天 14:20" },
        {
          card: [
            "「ledger」项目的团队「产品研发」 · 提问 #4 · 给发票加上 CSV 导出",
            "导出每次最多 10,000 行。保留这个上限，还是给更大的范围加分页？",
            "A. 保留上限", "B. 加分页", "建议：保留上限",
            "回复时带上 #4，如「#4 选 A」。",
          ],
          settled: "#4 你回答：保留上限",
        },
        { when: "今天 14:36" },
        {
          card: [
            "「ledger」项目的团队「产品研发」 · 等你审批 #5 · 给发票加上 CSV 导出",
            "「Codex」等你拍板",
            "T2 · 导出接口",
            "pip install httpx",
            "A. 允许一次", "B. 拒绝",
            "回复时带上 #5，如「#5 选 A」。",
          ],
          buttons: [["A. 允许一次", "main"], ["B. 拒绝", "deny"]],
        },
      ],
    },
    en: {
      name: "Feishu (Lark)", does: "Decide with a tap", tag: "Bot", entry: "Message Janus",
      said: [
        { when: "Today 14:20" },
        {
          card: [
            "The team Product dev in the ledger project · Question #4 · Add CSV export for invoices",
            "Exports are capped at 10,000 rows. Keep the cap, or add paging?",
            "A. Keep the cap", "B. Add paging", "Suggested: Keep the cap",
            "Reply with #4, as in \"#4 A\".",
          ],
          settled: "#4 You answered: Keep the cap",
        },
        { when: "Today 14:36" },
        {
          card: [
            "The team Product dev in the ledger project · Needs approval #5 · Add CSV export for invoices",
            "Codex needs your call",
            "T2 · Export endpoint",
            "pip install httpx",
            "A. Allow Once", "B. Deny",
            "Reply with #5, as in \"#5 A\".",
          ],
          buttons: [["A. Allow Once", "main"], ["B. Deny", "deny"]],
        },
      ],
    },
  },

  telegram: {
    zh: {
      name: "Telegram", does: "要文件，发文件", bot: "机器人", entry: "消息",
      said: [
        { when: "今天" },
        { me: "把桌面上的报价单发我，我在客户那边" },
        { text: ["找到了，桌面上只有这一份，昨天傍晚改过。文件接着发给你。"] },
        { file: ["报价单-终版.pdf", "1.2 MB"] },
        { me: "照这份意见改报价页，别的先不动", file: ["客户意见.docx", "38 KB"] },
        {
          text: ["看完了，一共三处：价格表的单位、联系电话和页脚的年份。草稿 2 写好了，带上这份文件，交给 storefront 项目的主控。你回「派2」就开工。"],
          buttons: [["派出草稿 2", "main"], ["不派草稿 2", "deny"]],
        },
      ],
    },
    en: {
      name: "Telegram", does: "Get files, send files", bot: "bot", entry: "Message",
      said: [
        { when: "Today" },
        { me: "Send me the quote on my desktop, I'm at the customer's" },
        { text: ["Found it. There is only one on the desktop, changed yesterday evening. The file follows."] },
        { file: ["Quote-final.pdf", "1.2 MB"] },
        { me: "Change the pricing page as these notes say, nothing else", file: ["Customer notes.docx", "38 KB"] },
        {
          text: ["Three changes: the units in the price table, the phone number and the year in the footer. Draft 2 is ready for storefront's hub, with this file. Reply \"dispatch 2\" and it starts."],
          buttons: [["Dispatch draft 2", "main"], ["Drop draft 2", "deny"]],
        },
      ],
    },
  },
};

const asked = new URLSearchParams(location.search);
const [app, lang] = [asked.get("app") || "wechat", asked.get("lang") || "zh"];
const words = WORDS[app][lang];
document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
document.documentElement.className = `${app} ${asked.get("theme") || "light"}`;
document.title = `Janus · ${words.name}`;

function el(tag, cls, ...inside) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...inside.filter(Boolean));
  return e;
}
const lines = (all) => all.map((line) => el("p", "", line));
const buttons = (all) => all && el("div", "buttons", ...all.map(([label, look]) => el("span", look, label)));

function file([name, size]) {
  const icon = el("i");
  icon.innerHTML = '<svg viewBox="0 0 24 24"><path d="M6 3h8l5 5v13H6zM14 3v5h5"/></svg>';
  return el("div", "file", icon, el("b", "", name), el("small", "", size));
}

function message(m) {
  if (m.when) return el("p", "when", m.when);
  if (m.card) {
    const card = el("div", "card", ...lines(m.card), m.settled && el("p", "settled", m.settled), buttons(m.buttons));
    return el("div", "row", el("span", "avatar"), el("div", "stack", card));
  }
  const said = el("div", "said", m.file && file(m.file), ...lines(m.me ? [m.me] : m.text || []));
  return el("div", m.me ? "row me" : "row", app === "feishu" && !m.me && el("span", "avatar"), el("div", "stack", said, buttons(m.buttons)));
}

const title = el("h1", "", "Janus", words.tag && el("span", "tag", words.tag));
document.body.append(
  el("div", "caption", el("h2", "", words.name), el("p", "", words.does)),
  el("div", "phone",
    el("header", "",
      el("div", "status", el("time", "", "9:41"), el("span", "battery")),
      el("div", "title", el("span", "back"), title, words.bot && el("small", "", words.bot), words.bot && el("span", "avatar"))),
    el("main", "", ...words.said.map(message)),
    el("footer", "", el("div", "entry", words.entry))),
);

// 放不下就说出来：画面外的字在图里看不到
const over = document.querySelector("main").lastChild.getBoundingClientRect().bottom + 10 - document.querySelector("footer").getBoundingClientRect().top;
if (over > 0) document.title = `放不下：多出 ${over}px`;
