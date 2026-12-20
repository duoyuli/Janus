// A card's answer is filled where the service's reply says, and is ready only when every need is
// filled: the page knows no card's rules (backend/crates/janus-view/src/cards.rs, `Reply`).

import assert from "node:assert/strict";
import { test } from "node:test";
import { type Reply, fill } from "../src/lib/reply.ts";

const question: Reply = {
  body: { type: "answer", key: "q1", subtask: "T1", answer: "", note: "" },
  pick: "answer",
  text: "note",
  needs: [{ at: ["answer"], title: "回答" }],
};

test("a question takes the option picked as its answer and the text as a note", () => {
  assert.equal(fill(question, { text: "只写了说明" }).ok, false);
  const r = fill(question, { pick: "测试", text: " 先试试 " });
  assert.deepEqual(r.body, { type: "answer", key: "q1", subtask: "T1", answer: "测试", note: "先试试" });
  assert.equal(r.ok, true);
});

test("where the reply takes the text alone, the text is the answer while nothing is picked", () => {
  const decision = { ...question, free: "answer" };
  const words = fill(decision, { text: " 中文 " });
  assert.deepEqual([words.body.answer, words.body.note, words.ok], ["中文", "", true]);
  const picked = fill(decision, { pick: "英文", text: "给海外读者" });
  assert.deepEqual([picked.body.answer, picked.body.note], ["英文", "给海外读者"]);
  assert.equal(fill(decision, { text: "  " }).ok, false);
});

test("a form sends its filled values and waits for the required ones", () => {
  const form: Reply = {
    body: { type: "input", key: "f1", subtask: "T3", member: "m3", action: "accept", content: {} },
    form: "content",
    needs: [{ at: ["content", "name"], title: "名字" }],
  };
  const empty = fill(form, { form: { name: "", tags: [], age: null, ok: false } });
  assert.deepEqual(empty.body.content, { ok: false });
  assert.deepEqual(empty.missing.map((n) => n.title), ["名字"]);
  const done = fill(form, { form: { name: "Ada", age: 0 } });
  assert.deepEqual([done.body.content, done.ok], [{ name: "Ada", age: 0 }, true]);
});
