# ADR：代码模式不再有开关

- 状态：已采纳（accepted），记录于 2026-12-22。取代 [ADR：MCP 路由的代码模式](20261126-run_code.md) 第 5 条（开关），其余各条不变。
- 信任边界：能做的事不变，脚本只能调用这个会话本来就能用 `call_tool` 调用的工具；少了一个不让 Agent 用 `save_as` 存 Skill 的办法。
- 相关文档：[资源库：代码模式](../domains/20261116-resource_library.md#mcp_router_code)、[安全边界：资源库](../operations/20261031-security.md#library)。

## 背景

「设置 › 资源库 › MCP」有「代码模式」开关，默认打开，关掉后 MCP 路由只给 `find_tools` 和 `call_tool`。用户梳理设置页时说（2026-12-22）：

> 有些开关都可以删掉，压根不用它。比如……代码模式：也可以直接关掉删掉。

这句话指的是开关。功能留着：它让几次调用一步做完，用不上的结果不进上下文，和用户看得到的行为没有关系，也就不需要用户来决定。

## 决策

1. 删掉开关，背后有工具就给 `run_code`。`run_code`、`save_as` 和程序 `janus-code-mode` 不变。
2. 数据版本 137 删掉 `configs` 里的 `code_mode` 一行，关掉过的也按打开算。`PUT /api/library/code-mode` 和 `GET /api/library` 的 `codeMode` 去掉。

## 取舍

- **关掉过的人升级后会重新有 `run_code`。** 它不能碰到新的东西；唯一多出来的是 `save_as`：Agent 可以把跑通的脚本存成资源库的 Skill，不经用户确认。这一点在原来的 ADR 里已经接受，存下的 Skill 在资源库里看得到、能删。
- **带代码的 Skill 不再有「装着却不能运行」的情况。** 以前关掉代码模式时会这样。

## 后果

- 资源库的 MCP 标签只剩服务器和「添加服务器」。
