# ADR：管家的思考级别先按模型服务的模型列表，再按 models.dev

- 状态：已采纳（accepted），记录于 2026-12-15。
- 相关文档：[管家：思考级别](../domains/20261202-steward.md#thinking)、[安全边界：模型价格的来源](../operations/20261213-security_sources.md#model_prices)、[安全边界：管家](../operations/20261206-security_steward.md#steward)。

## 背景

管家的思考级别原来只按 pi 的模型目录列出。目录不认识的模型（本机或网关后面的开源模型）一律给关、低、中、高，模型实际支持什么都显示不出来。比如 oMLX 上的 Qwen 支持 none、low、high、xhigh，设置里却是关、低、中、高：选「中」时实际按「高」问，「很高」选不了。

模型服务自己的模型列表（`/v1/models`）原来不作数，因为当时一个网关把本机的 Qwen 写成不会思考。现在网关会在列表里写出每个模型的级别（`supported_reasoning_levels`、`reasoning_levels`）。models.dev 也给大多数模型写了 `reasoning_options`（可选的 effort、能不能关），而 Janus 本来就在下载 models.dev 的数据来估算用量。

## 决策

1. 级别按顺序取第一个写明了的来源：模型服务的模型列表里这个模型的条目，然后是 models.dev，然后是 pi 的目录，都没有时用多数模型服务支持的关、低、中、高。
2. 模型列表由服务端请求：地址是接口地址加 `/models`（Anthropic 格式是 `/v1/models`），带上管家的密钥，用法和这种接口一致。不跟随重定向，不走系统代理（和 sidecar 访问模型时一样），限时 10 秒、限 16 MB，只当 JSON 数据解析。
3. 只认明确列出的级别。列表里只有一个 `reasoning` 开关时不算写明，继续查下一个来源；models.dev 写明不会思考（`reasoning: false`）时算数。认不出的级别名（例如 `ultra`）不列。
4. models.dev 的思考信息和价格在同一次下载里读，存在同一个 `cache/prices.json`。和价格一样，优先用模型厂商自己的条目，没有时用多数服务商一致的那份。
5. 取到的级别随 sidecar 的 `start` 带过去（`levels`），sidecar 把它写成 pi 的 `thinkingLevelMap`，由 pi 取最近的一档、决定发什么参数。

## 取舍

- **密钥多了一个用处，但没有发到新的地方**：密钥原来只交给 sidecar，由 sidecar 发给用户配置的接口地址；现在服务端也把它发给同一个地址的模型列表。不跟随重定向，所以密钥不会被转到别的主机。
- **models.dev 的数据开始影响模型请求**：原来最坏是用量估算不对；现在被篡改或写错的条目会让设置里列错级别，管家按错的级别请模型思考，可能被模型服务拒绝或者想得不够。这只影响 models.dev 认得、而模型列表没写级别的模型，用户在设置里能看到级别来自 models.dev，也能改选别的级别。
- **相信模型服务的列表**：它最了解自己的模型。写错时后果和上一条一样，设置里写明了级别来自模型服务。

## 后果

- 模型服务列出了级别的模型（例如经网关的本机 Qwen），设置里显示的就是它真实支持的级别，「很高」可以选，发出的是 `reasoning_effort: xhigh` 或 `thinking.budget_tokens`。
- 设置里的说明写明级别来自哪里：模型服务的模型列表、models.dev、pi 的目录，或者都没写。
- 之前存下的 `prices.json` 没有思考信息（`reasoning`），下次检查时重新下载。
