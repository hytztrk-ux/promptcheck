<p align="center">
  <img src="assets/banner.svg" alt="promptcheck：提示词的测试工具" width="820">
</p>

<p align="center">
  提示词的测试工具：把提示词和期望的回答写进一个 TOML 文件，在一个或多个模型上运行，看看哪里出了问题。
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <b>简体中文</b>
</p>

> 本文为英文 README 的翻译。如有出入，以[英文版](README.md)为准。

---

提示词是没人测试的代码。你改了一下系统提示词，或者换了一个更便宜的模型，一周后才发现 JSON 不再有效，或者回答里忘了提退款政策。promptcheck 把提示词和期望的回答放在代码旁边的一个 TOML 文件里。`promptcheck run` 把它们发给你列出的模型（任何兼容 OpenAI 的端点，包括 Ollama 这样的本地服务器，以及 Anthropic 和 Gemini），检查每一个回答，出问题时以非零状态退出，所以它在你的笔记本上和在 CI 中表现完全一样。它是一个二进制文件，不需要安装运行时，不需要账号，也没有遥测。

<p align="center">
  <img src="assets/run.svg" alt="promptcheck run 的输出：三个测试在两个模型上的八个结果，两个失败分别带有期望/实际对比和 JSON schema 违规，然后是模型比较和汇总" width="720">
</p>

<p align="center"><sub>发布版二进制文件的真实输出。这里的两个“模型”是一个本地模拟服务器，分别以兼容 OpenAI 和 Anthropic 的 API 格式回答，所以回答、延迟和 token 数都来自模拟服务器，而不是真实模型。价格是为示例编造的。</sub></p>

## 快速开始

目前从源码编译是安装方式（需要 Rust 1.88 或更高版本）。Linux、macOS 和 Windows 的预编译二进制文件在 [Releases 页面](https://github.com/hytztrk-ux/promptcheck/releases)。

```sh
cargo install --git https://github.com/hytztrk-ux/promptcheck --locked

promptcheck init     # 生成带注释的 promptcheck.toml
$EDITOR promptcheck.toml
promptcheck check    # 校验文件，不调用任何接口
promptcheck run      # 运行测试，有失败时退出码为 1
```

一个简单的测试文件：

```toml
[[provider]]
name = "local"
type = "openai"                          # 任何兼容 OpenAI 的端点
base_url = "http://localhost:11434/v1"   # 这里是本地 Ollama 服务器

[[provider]]
name = "hosted"
type = "anthropic"                       # 或 "gemini"
api_key = "${ANTHROPIC_API_KEY}"         # 密钥来自环境变量

[[model]]
name = "local"
provider = "local"
model = "your-local-model"               # 占位符：使用你的服务器列出的 ID

[[model]]
name = "hosted"
provider = "hosted"
model = "your-hosted-model"              # 占位符

[[test]]
name = "capital-city"
prompt = "What is the capital of {{country}}? Answer with the city name only."
cases = [
  { country = "France", capital = "Paris" },
  { country = "Türkiye", capital = "Ankara" },
]

[[test.assert]]
type = "equals"
value = "{{capital}}"
ignore_case = true

[[test]]
name = "extract-order"
system = "Extract the order as JSON: customer, items (name, quantity). JSON only."
prompt = "Hi, this is Deniz. Please send me 2 bags of Turkish coffee."

[[test.assert]]
type = "json_path"
path = "$.items[0].quantity"
equals = 2
```

除非某个测试列出了自己的 `models`，否则每个测试都会在每个模型上运行，报告会把它们并排比较。

## 功能

- **服务商：** 任何兼容 OpenAI 的对话端点（托管 API、网关、Ollama、llama.cpp 服务器、LM Studio）、Anthropic Messages API 和 Gemini API。支持为网关自定义请求头。密钥来自 `${ENV_VAR}` 引用，从不打印，即使 API 在错误信息中回显了密钥，也会被清除。
- **测试：** 系统提示词加用户提示词，或完整的消息列表；`{{variables}}` 配合 `cases` 和 `matrix`，让一个测试覆盖多组输入；每个测试可以单独设置模型列表、temperature、输出长度上限和超时。
- **断言：** `contains`（全部或任一，可选忽略大小写）、`not_contains`、`equals`、`regex`、`starts_with`、`ends_with`、按字符或单词计算的 `length`、`is_json`、`json_schema`（有文档说明的子集）、带期望值的 `json_path`、`latency`，服务商报告用量时可用的 `tokens` 和 `cost`，以及 `snapshot`。
- **评审：** 一种可选的断言，由另一个已配置的模型按评分标准给回答打分。因为它的结论在不同运行之间可能变化，所以凡是出现的地方都标记为非确定性。
- **不稳定的输出：** `--repeat 5 --pass-rate 0.8` 会把每个测试运行五次，四次通过即算通过。
- **报告：** 终端表格，包含每个断言的详情和期望/实际的逐行对比；模型比较（通过数、延迟、token 数、根据你填写的价格计算的费用）；`--format json`；供 CI 使用的 JUnit XML；以及用于 pull request 或任务摘要的 Markdown 报告。
- **缓存：** 回答按服务商、端点、模型和精确的请求体缓存，所以没有变化的测试不会再次消耗 token。`--no-cache` 跳过缓存。
- **快照：** `--update-snapshots` 把回答记录为纯文本文件，由你提交到仓库；之后的运行在回答变化时显示差异。
- **运行控制：** 并发上限、`--filter`、`--tag`、`--model`、`--fail-fast`，在遇到 429 / 5xx / 超时时按退避策略重试，并遵守 `Retry-After`。
- 英文和土耳其文输出（`--lang tr`，或从 `LANG` 获取），以及有文档说明的退出码：

| 退出码 | 含义 |
|---|---|
| `0` | 所有选中的测试都通过了。 |
| `1` | 至少有一个测试失败。 |
| `2` | 测试文件或命令行无效，`${VAR}` 未设置，或没有测试匹配过滤条件。 |
| `3` | 没有失败，但有些请求未能完成（网络、超时、HTTP 错误）。 |

`promptcheck check` 校验文件而不发送任何请求；未设置的密钥变量在这里只是警告，所以没有密钥的 CI 任务也能检查文件。`promptcheck list` 显示所有测试，以及一次运行会发出多少次调用。

## 工作原理

```mermaid
flowchart LR
    file[promptcheck.toml] --> plan[计划<br/>测试 x 用例 x 模型 x 重复次数]
    plan --> cache{命中缓存？}
    cache -->|是| check
    cache -->|否| api[兼容 OpenAI /<br/>Anthropic / Gemini API<br/>超时、重试]
    api --> store[(.promptcheck/cache)]
    api --> check[断言<br/>文本、JSON、延迟、用量]
    check -->|评审| judge[评审模型]
    check -->|快照| snaps[(.promptcheck/snapshots)]
    check --> report[表格 / JSON / JUnit / Markdown<br/>退出码]
```

测试、变量用例、模型和重复次数的每一种组合都是一次请求。请求在上限内并发运行；每个请求的回答一到就立即检查。缓存键是服务商类型、base URL、模型 ID、精确的 JSON 请求体和重复序号的 SHA-256；密钥和请求头不属于缓存键，也从不写入磁盘。

## 与常见方案对比

| | promptcheck | 临时写的调用 API 的脚本 | 托管评测平台 | 脚本语言的评测库 |
|---|---|---|---|---|
| 测试放在哪里 | 仓库里的一个 TOML 文件 | 分散的代码 | 服务商的网页应用或数据库 | 仓库里的代码和配置 |
| 需要安装什么 | 一个二进制文件 | 语言运行时和 SDK | 本地什么都不用装；需要一个账号 | 运行时及其依赖包 |
| CI 集成 | 退出码、JUnit、Markdown | 取决于你怎么写 | 通常是 API 或插件 | 通常不错 |
| 断言 | 固定的一套：文本、JSON、延迟、用量、评审、快照 | 你写什么就有什么 | 通常很丰富，带控制台和数据集 | 通常很丰富，可用代码扩展 |
| 数据是否离开你的机器 | 只发给你配置的模型 API | 同左 | 还会发给平台 | 与 promptcheck 相同 |

promptcheck 有意保持小巧。如果你需要自定义评分代码、大型数据集、人工审核队列或长期趋势控制台，评测库或平台更合适。promptcheck 用于在你修改提示词时，让一组提示词保持靠谱。

## 实测数据

在本版本、编译它的机器上测得（Linux x86_64，glibc，2 核，与其他编译任务共用）。这些是实测数据，不是保证。

| | |
|---|---|
| 发布版二进制文件（`target/release/promptcheck`，已 strip） | 4.2 MiB（4 436 504 字节） |
| 对一个没有人为延迟的本地模拟服务发送 200 个请求（100 个用例 × 2 个模型，并发 8） | 三次运行实际耗时 1.03 至 1.08 秒，峰值 RSS（`VmHWM`）7.1 至 7.4 MiB，3 个线程 |
| 再次运行同样的 200 个测试，全部回答来自缓存 | 5 至 9 ms |

模拟服务是一个 Python HTTP 服务器，很可能是无缓存数据中的瓶颈，所以请把它看作 promptcheck 自身工作量的上限。使用真实模型时，耗时取决于模型本身；与之相比，promptcheck 每个请求增加的开销很小。内存是在运行过程中从 `/proc/<pid>/status` 读取的。

## 文档

完整参考见 [docs/reference.md](docs/reference.md)：每个命令和选项、测试文件的每个配置项、每种断言类型、JSON Schema 子集、评审、缓存和快照的工作方式、报告格式，以及一个 GitHub Actions 示例。带注释的示例见 [`promptcheck.example.toml`](promptcheck.example.toml)；`promptcheck init` 生成的也是这个文件。

## 局限

promptcheck 0.1 不做或只做了有限支持的事情：

- **真实服务商 API 只在本地模拟服务器上演练过。** 测试套件和截图使用的模拟服务器模仿兼容 OpenAI、Anthropic 和 Gemini 的请求和回复格式，包括它们的错误响应体、401、带重试的 429、超时和格式错误的回复。在构建本版本期间，没有向任何真实的托管 API 或真实的本地模型服务器发送过请求。API 格式会变化；如果某个服务商改变了格式，promptcheck 可能需要更新。
- **不支持流式传输、工具、图片或结构化输出模式。** promptcheck 发送纯文本对话请求并读取回复的文本。JSON 模式、函数调用或视觉输入等服务商功能没有开放；`headers` 和 `max_tokens_field` 是唯一的服务商级别设置。
- **模型名称需要你自己提供。** promptcheck 没有模型或价格列表。示例中有意使用了占位符。
- **评审本身也是一个模型。** 它的结论在不同运行之间可能变化，其质量取决于评审模型和评分标准。它被标记为非确定性，但仍然计入通过或失败。
- **快照假定回答是可重复的。** 即使 temperature 为 0，服务商也不保证输出完全一致；请预料会有一些变动。
- **缓存永不过期**，每个请求和重复序号保存一份样本。想要新的回答时，删除 `.promptcheck/cache` 或使用 `--no-cache`。
- **token 数和费用来自服务商报告的用量**以及你自己填写的价格。如果服务器不报告用量，`tokens` 和 `cost` 断言会被跳过（在 JSON 报告中可见），而不是判为失败。
- **JSON Schema 只支持子集**（不支持 `$ref`、`oneOf`、`anyOf`、`allOf`、`format`）。不支持的关键字会在加载时被拒绝，而不是被忽略。
- **`ignore_case` 使用不带语言规则的 Unicode 小写转换**，所以土耳其文的 `İ`/`i` 和 `I`/`ı` 不会被视为相同。
- 土耳其文模式下部分内容仍是英文：`--help`、测试文件的校验错误、断言标签（使用测试文件的语法）、JSON Schema 违规详情和请求错误信息都是英文。
- 只在此处编译它的 Rust 版本（1.97）上检查过；最低 1.88 来自 `rust-version` 和依赖声明的最低版本，并没有用 1.88 工具链实际编译过。

## 路线图

只是想法，不是承诺：

- `promptcheck diff`，比较两份 JSON 报告（修改提示词前后）。
- 从单独的文件读取提示词（`prompt_file = "prompts/support.md"`）。
- 缓存过期和 `cache prune` 命令。
- 基于嵌入向量的 `similar_to` 断言，并明确标记为模糊匹配。
- 流式请求，用于测量首 token 时间。
- 在兼容 OpenAI 的格式不适用时，支持更多服务商格式。

## 参与贡献

欢迎提交 bug 报告和 pull request，可以用英文或土耳其文，也欢迎使用中文。参见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 许可证

[MIT](LICENSE) © promptcheck 贡献者

---

<p align="center"><sub>由 <a href="https://nexnexus.com">NEXNEXUS</a> 开发和维护。</sub></p>
