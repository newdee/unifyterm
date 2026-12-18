# `ut plugin serve`：把插件视图交给 keepane 的网页（草稿）

用户 2026-12-18 定（经 keepane 维护者转达）：UnifyTerm 管插件，keepane 的服务端只转发，网页按视图类型来画。
本稿是两边对接的接口。插件协议本身见 `plan-plugins.md`；这里只写桥多出来的部分。

ut-plugins 2026-12-18 答复了并发写、旧插件、多条日志流三个问题（keepane 消息 #609），结论已写进第二节和第三节。网页能用一个插件，要等 ut-plugins 那边做好 web 模式（第二节的约定）。

## 一、检测

1. keepane 不开用户的登录 shell，按下面的顺序找 `ut`，用第一个找到的（keepane 可能从桌面启动，它自己的 `PATH` 不全，所以要找安装方式的默认位置）：
   1. keepane 进程的 `PATH`；
   2. `UNIFYTERM_COMMANDS` 指的目录；
   3. 各安装方式的默认位置：

   | 系统 | 安装方式 | `ut` 在哪 |
   |---|---|---|
   | Windows | `install.ps1` | `%LOCALAPPDATA%\Programs\unifyterm\ut.exe`（设了 `UNIFYTERM_DIR` 时在那里） |
   | Windows | MSI、winget | `%ProgramFiles%\unifyterm\ut.exe` |
   | Windows | Scoop | `%SCOOP%\shims\ut.exe`，没设 `SCOOP` 时是 `%USERPROFILE%\scoop\shims\ut.exe` |
   | Windows | 命令的目录 | `%LOCALAPPDATA%\unifyterm\bin`（keepane 已经在找） |
   | macOS | Homebrew（cask 和 formula 都是） | `/opt/homebrew/bin/ut`（Apple 芯片）、`/usr/local/bin/ut`（Intel） |
   | macOS | `install.sh` | `~/.local/bin/ut` |
   | macOS | `.dmg` 拖进"应用程序"、`install.sh` 的应用 | `/Applications/UnifyTerm.app/Contents/MacOS/ut`、`~/Applications/UnifyTerm.app/Contents/MacOS/ut` |
   | Linux | `.deb` | `/usr/bin/ut` |
   | Linux | `install.sh` | `~/.local/bin/ut` |
   | Linux | Homebrew | `/home/linuxbrew/.linuxbrew/bin/ut` |
   | Linux | AppImage | 没有固定位置，只能靠 `PATH` |

2. 运行 `ut --version`。第一行是 `ut X.Y.Z (提交, N commands)`。版本低于 **0.41.0**（第一个带 `serve` 的版本）时，网页不显示插件这一块。
3. 真正的判断以 `hello` 回答里的 `bridge` 为准（见第三节）：版本号对，但 `bridge` 不是 keepane 认识的，同样不显示。
4. 找不到 `ut`、命令出错、5 秒内没有回答：都当作没有，不显示，也不报错给网页（写进 keepane 的日志）。

## 二、进程

- 常驻：一个 keepane server 最多一个 `ut plugin serve` 进程，为所有网页、所有插件服务。网页第一次打开插件这一块时 keepane 启动它；没有网页在看时由 keepane 决定何时结束（建议 5 分钟）。
- 结束：关它的标准输入即可。serve 给每个插件发 `shutdown`、等 2 秒，再结束插件的进程组或作业（和窗口的做法相同），然后退出。
- 传输：标准输入输出，**JSON-RPC 2.0**，UTF-8，一行一条，和插件协议相同。标准错误是日志，一行一条，keepane 写进自己的日志。
- 设置：serve 读的设置文件和窗口相同（默认位置，或 `UNIFYTERM_CONFIG` 指的文件）；数据目录同窗口（默认位置，或 `UNIFYTERM_DATA_DIR`）。插件列表就是设置里的 `[plugins.*]`。
- 插件的启动：不在 serve 启动时一起启动，而是第一次有请求要用它时才启动（`plugin/start` 或 `plugin/call`）。
  - 启动方式和窗口的相同，`initialize` 的参数也相同（`dataDir`、`settings`、`proxy`、`locale`、`host.settings`），区别有两点：
    - `startedFor: "web"`：只回答请求，**不订阅新消息、不开事件长连接**（飞书同一个应用的两条长连接会随机分走事件）。网页上的读和窗口里的读效果相同：在 `thread/get` 里把会话标成已读的插件，网页打开会话时同样标成已读（人确实看了）；`log/open` 同样开始读日志。插件作者不要把网页的读当成没有影响。
    - 不发 `host.nerdFont`，插件按"没有"处理，用 emoji 图标。
  - 插件退出时的重启规则和窗口相同：30 秒后重启，之后间隔加倍，最多 10 分钟。
- 顺序：对同一个插件，serve 一次只问一件事，按收到的顺序问（插件协议的规定）。不同插件之间并行，所以回答的先后可能和请求的先后不同，keepane 按 `id` 对。
- 后台插件的锁：serve **不拿** `plugin-NAME.lock`。窗口的那份照常运行；新消息和角标只在窗口里有，网页第一期没有。
- **插件要先认识 `"web"`，serve 才为它服务**（ut-plugins 2026-12-18 答复 #607）：
  - 旧插件（29 个都用 kit 的 `rpc::serve`）把不认识的 `startedFor` 当作 `check`：握手照常，但不跑后台读取，所以多数视图是空的；而且"只有窗口写"的判断写成了"不是 tools 就写"（14 个文件里 22 处 `if for_tools()`，一部分在 `check` 下本来就走不到），已确认旧插件在 serve 里会覆盖窗口文件的有 files 的 `current.json`、ssh 的 `tunnels.json`，其余几处 ut-plugins 改 web 模式时逐个核对。所以旧插件不能直接用。
  - 认识的插件在 `initialize` 的回答里回一个 `"startedFor": "web"`。serve 只为回了它的插件服务。没回的插件，serve 发 `shutdown` 结束它，状态是 `outdated`（见 `plugins/list`），网页显示"请更新这个插件"。旧宿主不认识这个字段，会跳过。
  - 回这个字段，就表示插件守下面的约定：
    1. 不跑后台循环，不开长连接，不订阅；数据过期就当场读（同 `tools`）。
    2. 不写只属于窗口的文件（files 的当前文件夹、ssh 的隧道表这类），判断写成"是窗口才写"。
    3. 不开属于插件进程、要一直开着的东西（ssh 的隧道）：serve 结束插件时它们会断。这类动作在 web 下回答一句 `note`，请人在电脑上做。
    4. 写 `dataDir` 里的文件时，按项修改、加文件锁、先读最新的一份（见下一条）。
  - UnifyTerm 自己的 `StartedFor` 加一个"不认识的值"分支，以后的新值不会让解析失败。
- **两份同时写 `dataDir` 会丢改动**（ut-plugins 答复）：kit 的写法是原子换文件，不会写坏，但窗口那份启动时读一次、之后整份写回，后写的盖掉先写的。serve 也写之后，两边互相覆盖，网页标的已读、加的条目会被窗口那份冲掉，反过来也一样。`ut mcp` 那份每次调用都重读、基本不写，所以现在还没出事（mcp 插件的 `calls.json` 例外，已经有同样的风险）。修法在 kit：共享的"保存文件"按项修改、加文件锁、读之前看修改时间，变了就重读。这一条做好之前，插件不回 `"startedFor": "web"`。ut-plugins 的用户 2026-12-18 定了：web 模式、29 个插件接入、并发保存、日志流测试一批做完一起发。
- 已读标记不是立刻同步的：网页 `thread/get` 标的已读，和窗口写进同一个保存文件，两边的标记会合并，不会再互相覆盖。窗口那份插件下一次读这个文件（修改时间变了就重读）时才知道；窗口的列表在下一次重读（`view/changed`、换筛选、重新打开视图）时才显示出来。反过来，网页在下一次来取时看到窗口标的。第一期接受这个延迟。

## 三、keepane → serve 的请求

### `hello`

第一条请求，其余请求都在它之后。

```json
{"jsonrpc":"2.0","id":1,"method":"hello","params":{"bridge":1,"client":{"name":"keepane","version":"0.x.y"}}}
```

```json
{"jsonrpc":"2.0","id":1,"result":{"bridge":1,"ut":"0.41.0","protocol":1}}
```

- `bridge`：本稿的版本，从 1 开始。只在桥的请求、通知或错误码有不兼容的变化时加 1。keepane 只认识自己写的那个值；对不上就不显示插件这一块。
- `protocol`：插件协议的版本（`unifyterm_plugin::PROTOCOL`，现在是 1）。
- `ut`：ut 的版本。某个字段从哪个版本起才有，按它判断（同插件看 `host.version`）。
- 请求里的 `bridge` 不是 serve 认识的：回答错误 `-32001`，`message` 写明两边的版本。

### `plugins/list`

```json
{"jsonrpc":"2.0","id":2,"method":"plugins/list","params":{}}
```

```json
{"jsonrpc":"2.0","id":2,"result":{"plugins":[
  {"name":"feishu","state":"running","manifest":{"…":"插件 initialize 的回答，经过宿主的检查"}},
  {"name":"docker","state":"stopped"},
  {"name":"github","state":"failed","why":"exited with code 1: token expired","again":1734500000000}
]}}
```

- 只列设置里有的插件，按名字排序。不为了列出而启动插件。
- `state`：`stopped`（还没启动）、`starting`、`running`、`failed`（`why` 是原因，`again` 是下次重启的时间，毫秒）、`outdated`（插件不认识 `"web"`，`why` 说明要更新它；不自动重启，keepane 调 `plugin/start` 时再试一次）。
- `manifest` 只在 `running` 时有。它是插件的清单，**经过宿主的检查**：没通过检查的动作已经去掉（如带 `sends` 却没有 `confirm` 的），去掉了什么写在 `leftOut`（一行一条）。标题、视图、筛选、动作都从这里读。

### `plugin/start`、`plugin/stop`

```json
{"jsonrpc":"2.0","id":3,"method":"plugin/start","params":{"plugin":"docker"}}
```

- `plugin/start` 的回答和 `plugins/list` 里的一项相同。插件已经在跑时直接回答。启动和握手最多等 10 秒。
- `plugin/stop`：发 `shutdown`，结束它。回答 `null`。keepane 可以在没人看这个插件时调用，不调也行（serve 结束时都会结束）。

### `plugin/call`：转给插件的请求

```json
{"jsonrpc":"2.0","id":4,"method":"plugin/call","params":{
  "plugin":"docker","method":"rows/list","params":{"view":"containers","filter":"Running"}}}
```

```json
{"jsonrpc":"2.0","id":4,"result":{"…":"插件的回答，原样"}}
```

- 插件没在跑时先启动它（同 `plugin/start`）。
- `method` 和 `params`、回答的格式都是插件协议的，见 `plan-plugins.md` 和 `ut plugin schema`。
- 允许的方法，分两类：
  - 读：`items/list`、`thread/get`、`rows/list`、`row/get`、`stats/get`、`log/open`、`log/close`、`file/get`、`people/suggest`、`sources/list`、`events/list`、`series/list`、`spans/list`。
  - 改：`action/run`。`sources/add`、`sources/update`、`sources/remove`、`sources/decline` 0.41 还不开放（网页第一期没有 sources 视图），等网页要做时一起加。
  - 其余（`initialize`、`shutdown`、`tool/call`、`sources/*` 的写）回答错误 `-32003`。`tool/call` 和 `sources/propose` 是给 agent 的，走 `ut mcp`。
- **权限在 keepane server 检查**：只看的网页只能发"读"的那一类；serve 不知道网页是哪种权限，所以 keepane 不能把只看网页的"改"请求转过来。
- 等多久：和窗口相同，`action/run` 1 分钟，其余 10 秒。超时回答错误 `-32000`，`message` 说明是超时；`action/run` 的超时说明里写"may have been done: look before running it again"。超时后 serve 重启这个插件（同窗口）。

### 日志流

- 协议给每条流一个 `stream` id，`log/lines`、`log/ended`、`log/close` 都按它分，一个插件可以同时开几条流。serve 不限制条数。
  - 依据：ut-plugins 给 5 个有日志的插件（docker、cloudflare、aws、syslog、logwin 系）加了测试：同时开两条，每条只收自己的行；关掉一条，另一条照常，关掉的不再收行。Windows 3 遍、Linux 3 遍、Mac 10 遍通过；"开新流时停掉旧流""关流什么都不做"两个变异都被抓到（2026-12-18，ut-plugins 的 web-mode 分支）。
  - 同一批里 ut-plugins 还修两处，修好之前插件不回 `"web"`：logwin（elasticsearch、loki）的跟随跟的是进程里"当前显示的搜索"，不是 `item` 指的那条，两个网页各自跟随会互相改掉；aws、cloudflare、logwin 的 `log/open` 不读 `since`（cloudflare 只能接实时，只丢掉 `time <= since` 的行，中间的空档补不回来）。
  - keepane 把 `(plugin, view, item, filter)` 相同的请求合成一条流，几个网页共用；keepane 存下的行由各网页按自己的位置取。
- 没有网页在读一条流时（建议 30 秒），keepane 发 `log/close`。插件不在看时不读日志，这是协议的规定。
- serve 或插件重启后，旧的流都不在了：keepane 按每条流最后一行的时间带 `since` 重新 `log/open`（同窗口）。

### `action/run` 多出的规则

serve 在转给插件之前检查，在插件回答之后改写回答：

1. 动作必须在清单里，并且在这个视图里有（`views`）。否则错误 `-32003`。
2. 动作带 `confirm`（会发出东西的动作一定带）时，`params` 里要有 `"confirmed": true`，表示人在网页上看过确认文字并按了确定。没有就回答错误 `-32005`，`data` 里给出要显示的确认文字。keepane 不能自动加这个字段。`confirmed` 不转给插件。
3. 插件在这次动作里请求的 `host/open`，serve 不在电脑上打开，而是放进回答的 `opens`（规则同窗口：动作之后 10 秒内、一次一个、只开 `http`/`https`、路径必须完整且存在）：
   ```json
   {"note":"Opened","opens":[{"url":"https://github.com/…","local":false}]}
   ```
   - `local: true`：网址的主机是 `localhost`、`127.0.0.0/8` 或 `::1`（如 OAuth 的回调），网页显示"请在电脑上完成"，不在手机上打开。
   - `{"path": …}`（用电脑上的程序打开文件，如 files 的 `x`）：keepane 把路径换成令牌，网页给一个"查看 文件名"的按钮，在手机上显示这个文件（图片、PDF、视频、文字），和 `preview` 一样。路径是文件夹时没有可显示的内容，网页写"请在电脑上打开"。serve 在 `opens` 里给出 `"folder": true`，让 keepane 不用自己去查。
4. 回答里的 `tab`（`{title, command}`）原样交给 keepane。keepane 先问用户，命令原样写出，用户同意后在电脑上开一个 pane 运行它，标题是插件名加 `title`。
5. 回答里的 `preview` 照旧是一个字符串（文件的完整路径，schema 里带 `x-ut-path`）。不是完整路径的，serve 去掉它，在 `note` 后面写"(not shown: … is not a full path)"（同窗口不读它）。文件在不在、多大，由 keepane 换令牌、取文件时看。

### 文件：`preview`、`file/get`、行详情的 `file`

这三处都会给出电脑上一个文件的路径。规则相同：

- 路径只能来自 serve 的回答。keepane server 把它记在一个随机的令牌下，网页只拿到令牌；网页拿令牌来取文件。**网页传来的任何路径都不读。**
- `file/get` 的路径，serve 先检查它在插件的 `dataDir` 里（同窗口，`FileGot::within`），不在就回答错误。
- 令牌只对当时那个网页有效，过期时间由 keepane 定。
- 哪些字段是路径，看 schema：路径字段带 `"x-ut-path": true`。keepane 在构建时从 schema 找出所有这种字段，把回答转给网页之前一律换成令牌，不手写清单。现在有：`file/get` 回答的 `path`、`row/get` 回答的 `file`（0.38 起，窗口最多读 64 MB）、`action/run` 回答的 `preview`、serve 加上的 `opens[].path`，以及 `initialize` 参数的 `dataDir`、`host/open` 参数的 `path`（这两个不经过网页）。以后新加的路径字段，也一样带这个标记。
- **文字里的路径不是令牌，照原样显示。** 表格单元格、行详情的文字、消息里出现的路径（files 的行、ssh 的密钥路径、db 的 SQLite 文件、mcp 的命令）是普通文字，和窗口里看到的一样。令牌防的是"网页拿一个路径让电脑读文件"，不是"网页看到路径"。网页不能把这些文字做成能打开、能下载文件的链接；能取到文件内容的只有带标记的字段换成的令牌。
- 插件不用改类型：路径放进协议规定的那几个字段即可，标记由 UnifyTerm 的 schema 加。
- UnifyTerm 这边，这个标记写在字段上（`#[schemars(extend("x-ut-path" = true))]`），协议的 Rust 类型不改。测试会检查：schema 里名字像路径（含 path、file、folder、dir、preview）却没有这个标记的字段，必须写进一份"不是路径"的清单（现在是消息的 `files` 和 `opens` 的 `folder`），否则测试失败。

## 四、serve → keepane 的通知

| 方法 | 参数 | 说明 |
|---|---|---|
| `plugin/notice` | `{plugin, method, params}` | 插件发的通知，原样转来：`view/changed`、`status`、`log/lines`、`log/ended`、`chart/points`（第二期才用）。`manifest/changed` 经过宿主的检查后才转（`params` 是检查过的清单，没通过检查的不转，写进日志）。`badge`、`notify` 不转（网页第一期没有）。`host/log` 写进 serve 的标准错误，不转 |
| `plugin/state` | 同 `plugins/list` 的一项 | 插件的状态变了：启动好了、退出了、在等重启 |

## 五、插件向宿主要的，由 serve 回答

| 方法 | serve 怎么做 |
|---|---|
| `secret/get` `secret/set` `secret/delete` | 和窗口相同：同一个 `secrets.db`，按插件名分开。密码不经过 keepane |
| `host/open` | 见上面的 `action/run` 第 3 条：放进回答，不在电脑上打开 |
| `person/confirm` | 回答 `{"answer":"cannot"}`（和窗口相同：只有 `ut mcp` 能问） |

## 六、错误码

插件自己的错误，和插件到时没有回答，都回答 `-32000`，`message` 是插件的话或原因。serve 自己的：

| 码 | 意思 |
|---|---|
| `-32001` | `bridge` 版本对不上 |
| `-32002` | 设置里没有这个插件 |
| `-32003` | 这个方法或动作不能从网页用 |
| `-32004` | 插件没在跑，启动失败（`message` 是原因） |
| `-32005` | 动作要确认，没有 `confirmed` |

## 七、类型和版本：`ut plugin schema`

- `ut plugin schema` 打印一份 JSON Schema（draft 2020-12）到标准输出。它由 schemars 从 UnifyTerm 自己的 Rust 类型生成，内容是：
  - 插件协议的所有消息（`types.rs`、`manifest.rs`：清单、视图、动作、每个方法的参数和回答、每个通知）；
  - 本稿的桥的消息。
- 顶层有 `"x-ut"`、`"x-protocol"`、`"x-bridge"` 三个字段，写明这份 schema 对应的版本。
- 输出是固定的：对象的键按字母排序，缩进 2 个空格，换行是 `\n`，结尾一个换行；同一个版本的 `ut` 每次运行逐字节相同，在任何系统上都相同。
- 同一份文件也提交在 UnifyTerm 仓库里（`docs/plugin-schema.json`）。测试会比对生成的结果和这份文件，代码变了而文件没跟着改，测试就失败。keepane 可以拿这份文件来比对，CI 上不用装 ut。
- UnifyTerm 的测试保证 schema 和代码一致：类型变了，schema 跟着变，提交的文件不跟着改测试就失败（`UT_WRITE_SCHEMA=1 cargo test -p unifyterm-plugin schema` 重写它）。所以每次改动都会在文件的 diff 里看见；`bridge` 的变化不兼容时，改动的人同时把 `BRIDGE` 加一。`x-ut` 是 UnifyTerm 的版本，所以每次发版这份文件也跟着重写。
- keepane 在构建时用它生成 TS 类型，把生成的文件提交进仓库。运行时只核对 `hello` 的 `bridge`。
- 兼容的规则和插件协议相同：加字段不改版本，读的一方跳过不认识的字段。网页遇到不认识的视图类型（`kind`）、组件或字段时，显示"请在 UnifyTerm 里看"，不报错。

## 八、分期

第一期（网页）：`inbox`、`table`（树形、`stats`、行详情）、`log`。网页不实时推送：keepane server 收下 `plugin/notice`（日志的行、`view/changed`），网页定时来取；`badge`、`notify` 不转，所以网页没有新消息提示和角标。只看的网页只能读。只显示本机的插件，配对机器上的不显示（keepane 定）。
第二期：`chart`、`timeline`、表格下面那张行的图表。
以后：`agenda`、`form`、`components` 的其余部分。

serve 本身第一期就转全部方法（见第三节），不按分期限制：网页画不了的，网页自己不发请求。

## 8.5 协议同批加的两样（ut-plugins 2026-12-18 核对 29 个插件时提出）

插件的 167 个动作都有 `title`，没有只靠按键的功能。核对中找到两处协议不够用、插件只好绕路的地方，根治在协议上，和 serve 一起做：

1. **动作的多个键 `keys`**：一个动作原来只能有一个 `key`，files 只好把 `h` 做成第二个动作 `up_h`（和 `up` 的 `-` 是同一件事），网页上就会有两个 "Up a folder" 按钮。改成动作可以写 `"keys": ["-", "h"]`，每个键的规则和 `key` 相同（冲突检查、`ut plugin check`、帮助都按每个键算）。`key` 和 `keys` 都写时，取两者合起来。旧宿主不认识 `keys`，只用 `key`，所以插件看 `host.version` 0.41.0 及以后再删掉 `up_h` 这类别名动作。网页不看键；在 web 运行里，插件现在就可以不报这类别名动作。网页不按标题去合并按钮（同名的两个动作不一定是同一件事）。
2. **动作回答的 `copy`**：files 的"复制路径"由插件自己写剪贴板，网页上点了，复制到的是电脑而不是手机。改成动作回答可以写 `"copy": "要复制的文字"`，由宿主放进它那边的剪贴板：窗口放进电脑的剪贴板，serve 原样转给 keepane，由网页放进手机的剪贴板。窗口复制后在底部说一句（和 `note` 一样）。旧宿主不认识 `copy`，所以插件看 `host.version` 0.41.0 及以后才用它，更早的照旧自己写剪贴板。serve 至少是 0.41，所以 web 运行里直接用 `copy`。

3. **列表"是谁的"：`of`**（logwin 的 hits、jobs 的 `job_runs`）：同一个视图会列不同东西的行（这次搜索的结果、这个任务的运行记录），插件原来把"现在看的是哪一个"存在进程里，几个网页共用一个进程时会互相改掉。`query` 和 `filter` 都已有别的用处（在结果里再筛、按级别筛），一次搜索又有 5 个字段，塞不进去（ut-plugins 2026-12-18 核对）。改成：
   - 动作回答的 `open` 加 `of`：`{"open": {"view": "hits", "of": "<搜索 id>"}}`，意思是"去这个视图，看这个东西的行"。`open.item` 意思不变：在列表里选中这一行。
   - `items/list`、`rows/list`、`stats/get` 加 `of`：宿主（窗口和网页一样）记住每个视图当前的 `of`，之后对这个视图的每次请求都带上，直到下一次 `open` 换掉它；直接切到这个视图（没经过 `open`）时不带。
   - 不叫 `item`：表格和收件箱里 `open.item` 已经是"选中这一行"，`stats/get` 的 `item` 已经是"光标所在的行"，再用 `item` 表示"是谁的"会混。日志、图表、时间线的 `item` 本来就是"是谁的"，不变。
   - 插件没收到 `of` 时退回原来的做法（最后一次搜索），旧宿主照旧能用。网页不按"从哪一行进来"去猜 `of`，只用 `open` 给的。

另外两类结果，草稿里已有做法，插件不用改：
- `host/open {url}`（11 个插件）：serve 不在电脑上打开，放进 `opens` 交给网页，在手机上打开；`local: true` 的除外。
- `host/open {path}`（files 的 `x`）和 `tab`（9 个插件）：文件换成令牌在手机上显示，文件夹写"请在电脑上打开"；`tab` 由 keepane 把命令原样给人看，人点"运行"后在电脑上开一个窗口运行（令牌只用一次，只看的网页没有这一步）。插件照常回 `tab`，不改成 `note`。
- `copy` 在网页上：手机浏览器只在人点了之后才让页面写剪贴板，所以网页显示这段文字和一个"复制"按钮。

## 九、UnifyTerm 这边要做的

1. `ut plugin serve`：复用 `unifyterm-plugin` 里已有的部分：`client::Client`（启动、握手）、`runtime`（重启）、`host::Host`（`secret/*`、`host/open` 的规则；`Host::opens()` 已经把"要开什么"交给调用方）。
2. `StartedFor::Web`，以及"不认识的值"分支；清单（`initialize` 的回答）读 `startedFor` 字段，没回 `"web"` 的插件在 serve 里是 `outdated`。
3. `ut plugin schema`：给协议的类型加 `schemars::JsonSchema`；路径字段带 `x-ut-path`；输出固定，提交 `docs/plugin-schema.json`，测试管着。
4. 协议加动作的 `keys`、动作回答的 `copy`、`open.of` 和列表请求的 `of`（8.5 节），写进 `plan-plugins.md` 第六节，窗口实现，schema 跟着变。
5. `plan-plugins.md` 第四节写上 `startedFor: "web"`；ut-plugins 的插件按它不开事件长连接。
