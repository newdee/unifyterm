# 插件协议（设计稿）

状态：用户 2026-11-29 同意设计要点和分期；三项待定已定（见第十四节）。

## 一、目标

邮件之外，让日历、飞书消息、GitHub 通知这类东西也能成为 UnifyTerm 里的一个视图，并且不用改 UnifyTerm 本身：
别人（或用户自己、或 agent）写一个独立的程序，按这份协议说话，装上就能用。

- 要做的：一个视图（和邮件一样替换终端区域显示）、打开它的键、标签栏上的数字、窗口底部的新消息提示、键盘操作、写和发（先确认）、给 agent 的只读和起草工具、插件自己的密码放进系统钥匙串。
- 不做的：插件不画界面（不传 HTML、不传像素），不在 UnifyTerm 进程里跑插件代码，不做插件商店（账号、评分、服务器）。插件源只是 GitHub 仓库里的一份清单（第三期，见第十三节）。

## 二、邮件现在接进 UnifyTerm 的 7 个点

插件协议就是把这 7 个点变成通用的：

| # | 邮件现在怎么做 | 插件里对应什么 |
|---|---|---|
| 1 | `MailView`：替换终端区域显示，四个区、NORMAL/INSERT/VISUAL | 宿主按插件声明的**视图类型**画，键盘方案共用 |
| 2 | Ctrl-Shift-M 打开 | `[plugins.NAME] keys = [...]` |
| 3 | 标签栏 ✉ 上的未读数 | 插件发 `badge` |
| 4 | 新邮件时窗口底部一条提示 | 插件发 `notify` |
| 5 | `mail.on_new` 跑一个程序 | `[plugins.NAME] on_new`，宿主统一实现 |
| 6 | `ut mcp` 的 `mail_*` 工具，只能起草 | 插件声明 `tools`，`ut mcp` 代为提供，同样只读和起草 |
| 7 | `[mail]` 设置、钥匙串里的密码、后台同步 | `[plugins.NAME.settings]` 原样交给插件；`secret/*` 由宿主加密保存（第八节）；同步是插件自己的事 |

## 三、方案选择

| 方案 | 好处 | 不行的地方 |
|---|---|---|
| 进程内动态库 | 快 | Rust 没有稳定 ABI，每个版本都要重编；插件崩溃会带走整个终端 |
| WASM | 有沙箱 | 网络、钥匙串、打开浏览器都要宿主另给接口；写插件门槛高 |
| 插件自己画网页（webview） | 插件想画什么都行 | GPUI 没有 webview；外观、键盘、主题和 UnifyTerm 不一致 |
| **独立程序 + 标准输入输出上的 JSON-RPC** | 任何语言都能写；崩溃只崩它自己；有成熟先例（LSP、MCP） | 插件只能用宿主提供的几种视图 |

选最后一种。外观和键盘统一是特性，不是限制：用户学一套键就能用所有插件。

## 四、传输和生命周期

- 宿主启动插件程序（设置里的 `command`），通过它的标准输入输出说 **JSON-RPC 2.0**，一行一条消息（和 MCP 的 stdio 传输相同）。标准错误是日志，宿主写进 UnifyTerm 的日志。
- 启动时机：`background = true` 的插件随窗口启动（要提示新消息的，如飞书）；否则第一次打开它的视图时启动。窗口关闭时宿主发 `shutdown`，再等 2 秒后结束进程。
- 结束插件时，它启动的程序一起结束：Unix 上是它的进程组，Windows 上是它的作业（0.33 起；以前用 `taskkill /T`，也结束它下面的程序）。插件给用户打开的程序（用系统打开一个文档、开编辑器、开终端）要在插件停止后留着，否则关 UnifyTerm、改设置、重启或更新插件时，用户的窗口和没保存的内容会一起没了（0.34，ut-plugins 的 files 插件提出）。这类程序由插件放到组外启动：Unix 上新开一个会话或进程组（`setsid`、`process_group(0)`）；Windows 上带 `CREATE_BREAKAWAY_FROM_JOB` 启动（宿主的作业允许，0.34 起）。Windows 拒绝时（0.33 的宿主，或 UnifyTerm 本身在一个不允许离开的作业里），去掉这个标志再启动，这时它和插件一起结束。用系统打开文件或文件夹，用 `host/open {path}`（0.35 起；见第八节）：由 UnifyTerm 打开，插件不用自己离开组。开编辑器、开终端这类插件自己启动的程序，照上面离开组。
- 插件进程退出了：30 秒后重启，之后每次间隔加倍，最多 10 分钟（和邮件同步一样）；视图里显示它为什么不在。
- 同一台机器上开多个窗口时，`background` 插件只在一个窗口里跑（和邮件同步的"一个窗口读一个邮箱"相同；机器上的锁 `plugin-NAME.lock`）。别的窗口收不到它的消息：图标变灰，提示里说明它在另一个窗口里跑；那个窗口关了，下一个窗口在 30 秒内接手（用户 2026-11-29 定）。

### 握手

宿主 → 插件 `initialize`：

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{
  "protocol": 1,
  "host": {"name":"UnifyTerm","version":"1.0.0","os":"macos","nerdFont":true},
  "dataDir": "<UnifyTerm 数据目录>/plugins/feishu",
  "settings": {"…": "[plugins.feishu.settings] 原样"},
  "proxy": "socks5://127.0.0.1:7890",
  "locale": "zh-CN",
  "startedFor": "window"
}}
```

插件 → 宿主（这就是插件的清单，不另写清单文件）：

```json
{"jsonrpc":"2.0","id":1,"result":{
  "protocol": 1,
  "name": "feishu", "title": "Feishu", "version": "0.1.0",
  "views": [{"id":"chats","kind":"inbox","title":"Chats","filters":["All","Unread","@me"]}],
  "actions": [
    {"id":"reply","title":"Reply","key":"r","on":"thread","input":"compose"},
    {"id":"read","title":"Mark read","key":"U","on":"item"}
  ],
  "tools": [{"name":"chats","title":"Recent chats","readOnly":true,"inputSchema":{"type":"object"}}]
}}
```

宿主只认它知道的协议版本；`protocol` 对不上时视图里说明版本不合，不启动。

`locale` 是用户的语言：设置 `language.shown` 选了 `en` 或 `zh` 时是选的那种（系统是同一种语言时保留系统的地区，如 `zh-TW`；否则 `en`、`zh-CN`），没选时是系统的（`zh-CN`；Unix 的 `zh_CN.UTF-8` 也读成这样；读不出时 `en`）。插件运行中这个设置改了，窗口把所有插件重启一次，让它们用新的语言（0.31 改）。`proxy` 是设置里 `[plugins.NAME] proxy`（写法同邮箱的，空则不给）。（0.11 改：0.10 固定发 `en`、不发 proxy，ut-plugins 的飞书插件反馈。）

等多久：`initialize` 和别的调用 10 秒，`action/run` 1 分钟（发送要经网络）；超时就当插件卡死、重启它，`action/run` 超时的说明里写"可能已经做了，再做之前先看一眼"。宿主一次只问插件一件事，按顺序。

`host.nerdFont`（0.36 加，ut-plugins 2026-12-08 提，用户定"窗口查，改字体时重启插件"）：设置的字体（`font.family`，或 `font.fallbacks` 里的一个）能不能画 Nerd Font 图标。窗口查的是字形，不看字体名：字体里同时有 U+F07B（文件夹）和 U+F15B（文件）才算有；"Maple Mono NF CN" 有，"Maple Mono CN" 没有；普通字体在 `fallbacks` 里写了 "Symbols Nerd Font Mono" 也算有。系统里没有的字体不算。只有窗口发这个字段；`ut mcp` 和 `ut plugin check` 启动的插件、旧版宿主都不发，插件当作"没有"。设置里的字体改了，窗口把所有插件重启一次，让它们拿到新的值（同 `locale`）。插件里的文字都用这个字体画（0.36），所以插件可以按它选图标：有就用 Nerd Font 图标，没有就用 emoji。

`startedFor`（第二期加，旧插件不认识会跳过）：`window` 窗口（视图、计数、提示）、`check` 是 `ut plugin check`/`add`（打个招呼就结束）、`tools` 是 `ut mcp` 为 agent 启动的（只用它的工具，不必收新消息）。

## 五、视图类型（宿主来画）

第一版只有三种。每种的键盘操作照邮件的方案（区、模式、`?` 帮助、状态行）。

### 排列和样式由 UnifyTerm 决定（用户 2026-11-29 同意）

插件不定义窗口和布局：它选视图类型，类型里显示哪几块由它声明的东西决定；宽度跟着窗口算（同 0.9.3、0.9.5 的做法）。
这样键盘方案（1–4 换区、h/l）和自适应只有一份，插件不会各自踩一遍重叠的问题。

- 一个插件可以有几个视图（飞书：消息 inbox、日程 agenda）：打开后最上面一行是视图切换，Tab 或数字换；标签栏上始终只有插件的一个图标。
- 放在哪（第二期）：`main` 替换终端区域（同邮件，第一期只有这一种）；`side` 终端右边的窄侧栏（同 agents 侧栏），适合边干活边看的飞书新消息、CI 状态。以后 agents 侧栏本身也可以是 keepane 提供的一个 `side` 插件。
  - 视图写 `place: "side"`（默认 `main`）：它照样在插件的完整视图里，同时出现在侧栏，宽 300，每个插件每个这样的视图一节，条目一行（`items/list`）。
  - 键 `keys.side`（默认 Ctrl-Shift-K，macOS Cmd-Shift-K；演示页写的 Ctrl+Shift+E 已经是"解释命令"）：没显示就显示并把键交给它；有键时再按一次收起。`j`/`k` 选，`Enter` 打开插件的完整视图并停在那一条，`q` 回到终端（侧栏留着）。Esc 不离开（0.27，同视图）。
  - 和 agents 侧栏同时开时是并排两列，不是上下分（演示页写的上下分没做）。
- 视图的 `opened`（用户 2026-12-01 定，"按推荐来"）：`"directly"`（缺省）或 `"from-item"`。`from-item` 的视图只表示一个条目（一个容器的日志、它的 CPU），只能从某一行用动作的 `open: {view, item}` 打开：不出现在插件面板和视图列表里，没有自己的键（`keys` 和 `view_keys` 都不给），不放侧栏（`place: "side"` 改回主区并说一句）。打开后它在视图列表里出现，写成"标题 · 条目"（日志用插件给的标题，比如容器名），换到别的视图后从列表里消失。不认识的值当作 `directly` 并说一句。旧版 UnifyTerm 不认识这个字段，照旧把它当普通视图列出来。
- 样式只给语义，不给像素：
  - `icon`：标签栏上的标记，1–2 个字符（"飞"、"📅"、"GH"）；没给、太长或含控制字符时用标题的第一个字。
  - `accent`：插件的强调色。
  - 标签 `tags`：一个词，或 `{text, color}`。
  - 视图的 `initials`：行首画一个圆，写标题的第一个字（人、群）。
  - 颜色只能写主题的颜色名 `red green yellow blue magenta cyan`，UnifyTerm 换成当前主题里的那个颜色；17 套主题、深浅色下都协调。不认识的颜色名当作没有颜色。不开放十六进制色值、字体、布局、CSS。

### `inbox`：列表 + 会话

适合聊天、通知、工单。和邮件同一个样子：左边筛选和列表，右边一条会话的消息气泡，底下写回复。四块里显示哪几块：

| 块 | 什么时候有 |
|---|---|
| [1] 筛选 | 视图声明了 `filters` |
| [2] 列表 | 一定有 |
| [3] 会话 | 插件提供 `thread/get`（第一期都有；只有列表的通知类视图，按 Enter 运行动作，后面需要时再加） |
| [4] 写 | 插件有 `input: compose` 的动作；没有就是只读的 |

- 宿主 → 插件 `items/list` `{view, filter, query, cursor}` → `{items, next}`
  - item：`{id, title, subtitle, time, unread, tags:[…], waiting:"you"|"them"|null}`
- 宿主 → 插件 `thread/get` `{view, id}` → `{id, title, people:[…], messages:[…], draft}`
  - message：`{id, author, mine, time, text, format, base, quoted, files:[{name, bytes}]}`（`format`、`base` 是 0.24 加的，见第十八节）
  - `text` 是纯文本，宿主照纯文本显示（不执行、不加载任何外部内容）
  - 宿主记住读过的会话（0.19.1，用户 2026-12-01 提："切换聊天后要好一会右边才加载"）。每个视图分开记，最多 50 个，最早读的先丢；插件换了一次运行就全部清掉。
    - 再选中一个读过的会话时，先立刻显示上次读到的内容，同时照常发 `thread/get`，回答到了原地替换。光标原来在最后一条，就跟到新的最后一条；用户移动过光标，就停在原来那条消息上。
    - 没读过的会话，等回答时显示 "reading…"，不再显示上一个会话的消息（以前会显示，这是一个 bug）。
    - 每次选中都照常发 `thread/get`，所以插件"打开即已读"的行为不变。
- 附件：`file/get` `{view, item, message, index}` → `{path}`（插件把文件写进自己的 `dataDir`）
- 已读：`thread/get` 就是"用户打开看了这条"。服务没有"标已读"接口时（飞书），插件可以在自己的 `dataDir` 里记"在 UnifyTerm 里打开过"。标不标已读、何时标，由插件决定（聊天通常打开即读）；未读数变了，插件发 `badge` 和 `view/changed`。UnifyTerm 不另发"标已读"。

### `agenda`：日历

按天列出事件，`j/k` 换事件，`h/l` 换天，`w` 周视图。

- `events/list` `{view, from, to, filter}` → `{events:[{id, title, start, end, allDay, where, calendar, status, people, text}]}`
  - 宿主每次要一周（周一 0 点到下周一 0 点，本地时间，毫秒）。`calendar` 是标签（`{text, color}`）；`status` 是用户自己的回复：`accepted`（默认）、`tentative`、`declined`、`invited`（等你回复）；`people`：`[{name, address, answer}]`。
- 动作同样由插件声明（接受、拒绝、新建）：`on: item` 的动作作用于选中的事件（`item` 是事件 id），`on: view` 的也能在事件区按。
- 实现时的决定（第二期，按演示页的推荐）：左边视图下面放小月历；按周是 8:00–20:00 的时间格（有更早、更晚的事件就加宽），窗口窄于 900 像素时按天显示；`[`/`]` 前后一周。

### `table`：表格（第五期，用户 2026-12-01 看过演示页，"按推荐来，四个都做"）

适合 Docker 容器、Kubernetes 的 Pod、CI 任务、进程：一行一个东西，列由插件声明。上面一条写插件、视图和筛选（0.32 起，见下面"视图和筛选画在哪里"），下面是表格；视图写了 `details` 时右边是选中行的详情。

- 视图：`{"id", "kind": "table", "title", "filters", "columns": [...], "details": true, "refresh": 5}`
  - 列：`{id, title, kind, grow}`。`kind`：`text`（默认）、`number`（右对齐，按数字排）、`time`（毫秒时间戳，显示成离现在多久："12s""3m""2h""4d"，按时间排）、`bytes`（显示成 B/KiB/MiB/GiB，按数字排）、`share`（0 到 1，画成小条加百分数）、`tag`（`{text, color}` 或字符串，同 inbox 的标签）。不认识的 `kind` 当 `text`。`grow: true` 的列占剩下的宽度（没有就第一列）。没有列、两列同 id 的视图不收，说明原因。
  - `refresh`：秒，2–600。视图显示时宿主按这个间隔重取；不写就不定时取，靠插件发 `view/changed`。超出范围的改成最近的边界，并说一句。
- `rows/list` `{view, filter, query, cursor}` → `{rows, next, counts}`
  - `counts`（0.32，可以不给）：`{"筛选名": 行数}`，每个筛选留下几行，插件来数（筛选是插件做的）。第一页（不带 `cursor`）的回答里给；带 `cursor` 的下一页不改它，定时重取时换成新的；第一页的回答里没有 `counts`，就清掉，不留旧数字。换筛选时，新的回答到之前，旧数字照旧显示。不是 0 或正整数的一项（负数、小数、字符串）和不是视图筛选的名字，只丢掉那一项，行照常读。筛选按钮上写数字；没给的不写。旧版 UnifyTerm 不认识这个字段，读回答时跳过它，所以插件可以对任何版本都给。
  - row：`{id, cells: {列 id: 值}, tone}`。值按列的 `kind` 读：读不懂的显示成空。`tone`：`faint`（停了、完成了：整行变淡）或主题色名（`red`：整行的第一列用这个颜色；侧栏里排在前面）。
  - 重取后光标留在同一个 `id` 上；那行没了就留在同一个位置。
- `row/get` `{view, id}` → `{title, fields: [{label, value}], text}`（`details` 为 true 时才问；`text` 是纯文字，等宽显示，像 `kubectl describe`）。
- 宿主做的：`s` 换排序的列（第一次是第一列，再按换下一列，最后一列之后回到插件给的顺序），`S` 反过来；数字、时间、字节、占比按数字排，其余按文字（不分大小写）；只排已经取到的行。`/` 搜索：宿主在已取到的行里按文字筛（每一格都比），同时把 `query` 交给插件（插件可以自己筛，结果一样）。`next` 存在时，光标到最后一行就取下一页。
- 窄的时候：详情占 300 像素，窗口窄到放不下时最多占一半（0.33，原来固定 300 像素，窗口窄于约 420 像素时盖住表格）；放不下的列从右往左藏（`grow` 的列和第一列不藏），标题旁写藏了几列；还是比表格宽的行在表格的边上截断，不画到详情下面。
- 行多的时候（0.33）：表格和时间线只画看得见的行（GPUI 的 `uniform_list`），所以每行一样高：表格 32 像素，时间线 24 像素。原来每一行都生成元素，插件给到上限（时间线 2000 行）时会卡。光标移到看不见的行时，视野滚最少的距离把它带进来；时间线原来移动光标时不滚，光标会跑到视野外，这次一起改了。
- 视图和筛选画在哪里（0.32，ut-plugins 提，用户看过演示并同意）：左栏里还有东西要列的视图，保留左栏：inbox（列表）、agenda（小月历）、chart 和带 `chart` 在下面的表格（左栏列出图的各条线：颜色、光标处的值、`1`–`9`、点一下隐藏或显示）。其余的视图（table、sources、log、timeline）不要左栏，在主区上面画一条：插件的标记和名字、视图、筛选（连在一起的按钮，带 `counts` 的数字）。插件的状态（启动中、退出了）只在插件没有运行时有，那时没有视图，照旧画在左栏里。窗口窄时这一条折成两行，不截断筛选。按键不变：`[1]` 照旧把键交给视图和筛选。左栏让出的宽度（窗口的 26%，240–340 像素）给表格，藏掉的列变少。插件的清单不用改。
- 多选：`Space` 标记当前行并下移，`Esc` 清掉标记。动作写了 `many: true` 时，按它就对所有标记的行做（`action/run` 多一个 `items`，确认框列出全部）；没写 `many` 的动作只对光标所在的行做，有标记时说一句。
- 侧栏：`place: "side"` 的表格在侧栏里每行只显示第一列和第一个 `tag` 列；`tone` 是颜色的行排在前面（`faint` 的排最后），其余照插件给的顺序。`Enter` 打开完整的表格并停在那一行。

### `log`：日志流（第五期）

一条不断往下走的文字流：一个容器、一个 Pod、几个 Pod 合在一起。

- 视图：`{"id", "kind": "log", "title", "filters"}`。
- 打开：`log/open` `{view, item, filter, since}` → `{stream, title, sources}`。`item` 是从哪里来的（表格的动作用 `open: {view: "logs", item}` 把人带过来；直接打开视图时没有，插件给默认的那条流）。`since` 是已经有的最后一行的时间（毫秒），重新打开时带上，插件从那以后接着给（`docker logs --since`、`kubectl logs --since-time`），不重复也不缺。`sources` 是几个来源时的名字，每行前面画出来、按顺序分颜色。
- 插件 → 宿主（通知）：`log/lines` `{stream, lines: [{time, text, level, source}]}`，一次最多 1000 行（多的宿主丢掉并记日志）；`log/ended` `{stream, why}`：这条流结束了（容器停了），视图写出原因，`o` 重新打开。`stream` 不是当前那条的通知不要。
- 关闭：视图收起、换到别的视图或条目、换了筛选、换到别的插件、插件停了、窗口关了，宿主发 `log/close` `{stream}` → `{}`（是请求，插件要回答，空的就行；当作通知不回答的，会被当成卡死）。不在看时不读。插件重启后（哪怕打招呼的内容一样）宿主当作新的一次运行，重新 `log/open`。`log/open` 的回答到达之前来的 `log/lines` 先存着（最多 16 条消息），回答说的是它们的流就接上。
- `level`：`error`、`warn`、`info`、`debug`、`trace`，或者不给；按主题色画（错误红、警告黄、信息蓝、调试和跟踪淡）。`text` 是纯文字；里面的 ANSI 颜色码：前景色 8 色（含亮色）换成主题里的同名颜色，粗体保留，别的控制序列全部去掉（用户定的推荐做法）。
- 宿主留最近的 `[plugins.NAME] log_lines` 行（默认 10000，100–100000），多出的从最旧的删，顶上写"更早的行已丢弃"。
- 键：跟随时新行从下面进来，自动滚到底；往上滚或 `Space` 停住，右下角数着新来几行；`G`/End 回到底并接着跟，`g`/Home 到顶。`/` 搜索并高亮，`n`/`N` 下一处、上一处；`f` 只看有这个词的行（所以在日志里换筛选用 `F` 或点筛选）；`v` 换最低级别（全部 → 信息以上 → 警告以上 → 错误）；`t` 显示 / 隐藏时间；`w` 折行；`y` 复制光标所在的行（没有光标时复制看得到的最后一行）。

### `chart`：图表（第六期，用户 2026-12-01 看过演示页，"按推荐来，五个都做"）

把数据画成折线、面积、柱形或散点：监控指标（CPU、内存、请求数）、CI 每次构建的时长、测试的分布。左边是视图、筛选和序列（每条的颜色、当前值，`1`–`9` 开关），右边是图。

- 视图：`{"id", "kind": "chart", "title", "filters", "refresh", "place", "chart": {...}}`
  - `chart.type`：`line`、`area`、`bar`、`scatter`；不认识的这个视图不收，说明原因。
  - `chart.x.kind`：`time`（毫秒时间戳）、`number`、`category`（x 是 `categories` 里的位置）；`chart.x.title` 可选。
  - `chart.y.kind`：`number`、`bytes`（显示成 KiB/MiB/GiB）、`share`（0–1，显示成百分数）、`duration`（毫秒，显示成 ms/s/m）；`title`、`min`、`max` 可选（给了就用；没给从 0 起，数据有负数时从最小值起）。
  - `chart.stacked`：面积和柱形一层叠在前一层上面。
  - `chart.ranges`：x 是时间时可选的范围，写成 `15m`、`1h`、`6h`、`24h`、`7d`（数字加 s/m/h/d），宿主用 `-`/`+` 在其中换（用户定：时间范围由宿主管，所有插件的键一样）。不写就只有一个范围：插件给什么画什么。写不对的留下不用并说一句。
- `series/list` `{view, filter, item, from, to}` → `{series, categories, marks}`。`item` 是从哪里来的（表格的动作用 `open: {view: "cpu", item}` 把人带过来，比如一个容器的 CPU）；直接打开视图时没有。
  - series：`{id, title, color, points: [[x, y], …]}`。`color` 是主题色名，不给就按在列表里的位置取（图里和侧栏同一个颜色）。散点的离群点由插件放进另一条序列（自己的颜色）。
  - `from`/`to`：x 是时间、视图有 `ranges` 时，宿主按选中的范围给（`to` 是现在）。
  - marks（用户定）：`{x, text, color}`，在 x 处画一条竖线写一句话（"deploy 2.4.1"）；十字线走到附近时读出来。
- `chart/points`（通知，用户定）：`{view, series: [{id, points}]}`，实时追加点：接在对应序列后面；x 是时间时，早于范围起点的点从前面删掉；每条最多留 100000 个，多了从最早的删（没有范围的图不会一直长）。插件读过这张图以后就可以一直发：宿主在图表视图或侧栏里有这张图时接上（侧栏每条只留最近 40 个点），都没有时丢掉。
- 宿主做的：
  - 坐标轴：按数据算刻度（数值取 1/2/5 的倍数，时间取整到分钟、小时、天），按 `y.kind` 写单位。刻度先选一个单位（字节 B、KiB、MiB…；时长 ms、s、m；数字的 k、M、G；占比的 %），取不超过一格步长的最大那个，在这个单位里取 1/2/5 的倍数，也用它来写，小数位按步长定（200 MiB、0.2 ms、2k、0.5%），两个刻度不会写成一样。
  - 十字线：`h`/`l` 沿 x 一格一格走（格是所有可见序列的 x 合在一起），`H`/`L` 一次十格，`g`/`G` 最左、最右；在最右时跟着最新的点走。旁边读出每条可见序列在那一点（最近的点）的值，和附近的标记。
  - 序列：`1`–`9` 显示或隐藏第几条；`/` 按名字筛序列。
  - 时间范围：`-`/`+`，换了就重取。
  - 数值表：`t` 把图换成表（一行一个 x 格，最新的在上，一列一条序列），`y` 复制十字线那一格的值。
  - 抽样（用户定）：一条序列超过 2000 个点时，画的时候按形状抽样（LTTB，保留峰和谷），十字线和数值表用原始的点。
  - 侧栏（用户定）：`place: "side"` 的图在侧栏里每条序列一行：名字、最近 40 个点的小折线、当前值；`Enter` 打开完整的图。
- 不做的：饼图（比例用柱形更好读）、双 y 轴（容易误读）、插件自定义颜色值和字体（只用主题色名）。插件页、侧栏和插件视图里的文字都用设置的字体（`font.family`、`font.fallbacks`，同终端；0.36 起，ut-plugins 2026-12-08 提：以前只有详情的正文用它，别处是 GPUI 给窗口的默认字体，files 的 Nerd Font 图标在列表里画成方块）。

### `form`：表单

登录、设置、新建事件时用。宿主画字段，插件收结果。

- 动作写 `input: {"form": {title, fields, submit}}`；字段：`{id, label, kind: text|secret|multiline|people|choice|date|time, required, value, choices, hint}`。读不懂的表单、没有字段、两个字段同 id、不认识的 kind、没有选项的 choice：这个动作不收，说明原因。
- 交给插件：`action/run` 的 `form` 是 `{字段 id: 值}`，值是文字，`people` 是地址的数组。会发东西的动作照样先问。
- `people` 字段在输入时调 `people/suggest {query}` → `{people:[{name, address}]}` 列出联系人（邮件的 To/Cc 以后也这样）。
- 宿主检查：必填项；`date` 是 `YYYY-MM-DD`，空的从当前显示的那天开始；`time` 是 `HH:MM`；`choice` 必须是选项之一。`secret` 显示成圆点，UnifyTerm 不存，交给插件。
- 实现时的决定：表单是盖在视图上的卡片（同文件卡片）。

## 六、动作

插件在清单里声明动作：`{id, title, key, on: view|item|thread|message, views, sends, confirm, input}`（`views`：只在这几个视图里有，空则每个视图都有）。

- `key` 是在那个区里按的键；和宿主自己的键冲突时，宿主的键优先，帮助里写明哪个没生效。
  - 在哪个区按（0.19；0.20.2 改）：`on: item` 在行上（表格的行、日志的行、图表、日历的事件、inbox 的列表），`on: thread`/`message` 在会话里（只有 inbox 有），`on: view` 在这个视图的每个部位都能按：视图列表、行、会话，都在 NORMAL 模式下，正在输入时不算（ut-plugins 2026-12-02 提：RSS 的 `a`、`R` 原来要先按 `1` 回到视图列表）。同一个键的先后：先是 UnifyTerm 在这个部位自己的键，再是这个部位的动作（行上的 item 动作、会话里的 thread/message 动作），最后是视图的动作。所以 GitHub 的 `a`（approve，在会话里）在会话里仍然优先。
  - `keys` 按部位给出：`parts(kind, on)` 是动作在哪些部位按，`taken_at(kind, part)` 是这个部位被 UnifyTerm 先拿走的键，`taken(kind, on)` 是这个动作在每个能按的部位都被占的键（这种动作在这个视图里永远不生效）。`taken_in` 对每个被占的部位报一条；视图动作的那条写明部位（"…, in the rows: sort"），只在一个部位按的动作写法不变。
  - 宿主先拿的键只有一份清单，在 `unifyterm-plugin` 的 `keys` 模块（ut-plugins 2026-12-01 提，原因是 procs 0.1.0 把"结束进程"放在 `k` 上，而表格里 `k` 是上移，没有任何检查发现）：
    - `keys::taken(kind, on)`：这一种视图里、这一种动作的键被宿主先拿走的那些，以及宿主拿它做什么。
    - `keys::taken_in(manifest)`：清单里每个被先拿走的动作键，每个视图一条（没写 `views` 的动作算在每个视图上）。
  - `h` 是向左（0.36 改，ut-plugins 2026-12-08 提，用户定："H键应该是向左跳转"）：在会话区，`h` 回到左边的列表。在列表本身（收件箱的列表、表格的行、日志的行、条目），左边没有别的部位，`h` 交给插件的动作；插件没有 `h` 的动作时什么也不做，和以前一样。部位自己的键里有向左的，照旧先拿：图表的光标左移、日历的前一天、时间线的时间光标、视图那一排的上一个。所以 `keys::EVERYWHERE` 不再有 `h`，向左的 `h` 只在视图列表和会话区（`keys::LEFT`）。插件要用 `h` 时照常在动作里写 `"key": "h"`；0.35 及以前的宿主把它算作"被占"（`ut plugin check` 和日志会说，动作不运行，不会拒绝清单），插件看 `host.version` 0.36.0 及以后再发。
    - 宿主自己的分发用同一份清单，测试把每个可打印字符都按一遍，核对清单和实际分发一致。
    - `ut plugin check` 列出冲突（只是提醒，不拒绝插件，动作在键没被占的视图里照常能用）；插件说完 hello 时宿主把冲突写进日志；`?` 帮助写明在哪个视图里被什么占了。
    - 清单变了（宿主加了键），发布说明里写明：以前能用的动作键可能失效。
  - 0.19.2 清单的变化（用户 2026-12-01 定："jk 给人的感受都是上下跳转"，"左右键太远"）：插件的视图是横着的一排，现在 `[`/`]` 在任何区域都直接切到上一个/下一个视图（循环，和 `f` 切筛选一样）；在 [1] 里 `h`/`l` 切到旁边的视图（到头就停），`g`/`G` 切到第一个/最后一个，`j` 和 Enter 下到列表，`k` 什么也不做。所以 `[`、`]` 不再能给插件动作用（日历的事件区里它们仍然是按周移动）。邮件的邮箱列表是竖的，`j`/`k` 照旧，`[`/`]` 换邮箱。
  - 日历的事件区以前先给插件的动作，`q ? f F 1-4` 可能被动作占掉，按了不能离开、打不开帮助。0.19 起和表格一样，宿主的键优先。
  - Esc 不离开视图（0.27，用户定：写完字、选完习惯按 Esc，原来会被送回终端）。写字、选择时 Esc 回到 NORMAL；NORMAL 里 Esc 收回搜索、标记的行、时间光标，没有可收回的就什么都不做。离开只用 `q`（`EVERYWHERE` 里本来就有，插件的动作占不了）。邮件和插件侧栏同样。
- `confirm`：宿主先弹确认框，按 `y` 才执行。**会发出东西的动作必须带 `confirm`**（宿主检查：动作有 `sends: true` 却没有 `confirm` 的，宿主拒绝这个动作）。
- `input: "compose"`：宿主打开写的区（收件人、正文，和邮件一样；第一期只有正文，收件人等 `people/suggest` 一起做）；会话有 `draft` 时，开始回复就把草稿放进写的区（0.12）；`input: {form}`：宿主打开这张表单。
  - 只有这个视图里有带 `input: "compose"` 的动作（不论 `on`），才画写的区，才有区域 [4]（`4` 键、Tab、帮助里的那一组）。没有的视图（RSS 的文章只读）会话占满整个高度，`4` 不起作用。插件发 `manifest/changed` 加了这种动作，就跟着有（0.20.1，ut-plugins 2026-12-02 提）。
- 执行：宿主 → 插件 `action/run` `{action, view, item, message, compose}` → `{note, open}`
  - `compose`：`{to, cc, subject, body}`，只有写的动作才带。发到哪里（`view` `item` `message`）按开始写的那一刻定，之后换了选中的会话也不变；换会话时没发出去的回复丢掉（和邮件一样），新写的留着。
  - `items`（第五期）：表格里标记了几行、动作写了 `many: true` 时，是这几行的 id（`item` 仍是光标所在的那行）。旧插件不认识它，所以只有声明了 `many` 的动作才会收到。
- 回答里的 `tab`（第五期，用户定的推荐做法）：`{title, command: ["kubectl", "exec", "-it", "api-7f9c", "--", "sh"]}`。宿主先问"开一个标签页运行：……？"（命令原样写出），按 `y` 才在新标签页里运行它，标签页标题是插件名加 `title`。只在用户按了这个动作之后、作为它的回答才收；插件本来就以用户的权限运行，这一步不多给权限，只是让人看得见、先同意。`command` 为空的不收。

## 七、插件主动告诉宿主的（通知，没有回复）

| 方法 | 参数 | 宿主做什么 |
|---|---|---|
| `view/changed` | `{view, items?}` | 视图开着就重新取列表；打开着的会话在 `items` 里（没给 `items` 就是都变了）时也重读这个会话，光标留在原来那条消息上（0.12）。读取出错时，错误写在视图的提示里；同一种读取（列表、行、详情、数字条、图、时间线、日志、会话、日程、来源）下次成功时，这句提示收回，之后动作写的提示不动（0.26.2）。所以插件可以先拒绝"正在读取…"，读好了再发 `view/changed` |
| `badge` | `{view, count}` | 标签栏上这个插件的图标显示数字 |
| `notify` | `{view, item, title, body}` | 窗口底部一条提示（和新邮件共用一个位置，新的替换旧的）；跑 `on_new`：占位符 `{title}` `{body}` `{view}` `{item}` `{plugin}`，邮件的名字按位置也认（`{from}` 是 title，`{subject}`/`{snippet}` 是 body，`{thread}` 是 item，`{account}` 是插件名）；notify 本身以 JSON 写到它的标准输入 |
| `status` | `{text, tone}` | 视图顶部的状态行（"已同步 10:42"、"登录过期"） |
| `host/log` | `{text}` | 写一行进 UnifyTerm 的日志 |
| `log/lines` | `{stream, lines}` | 日志视图开着那条流时，把这些行接在后面（第五期） |
| `log/ended` | `{stream, why}` | 那条流结束了：视图写出原因（第五期） |
| `chart/points` | `{view, series}` | 图表视图或侧栏里有这张图时，把新点接在对应序列后面（第六期） |
| `manifest/changed` | 整份清单，和 `initialize` 的回答一样 | 插件运行中提供的东西变了（加了一个日历，有了它的筛选和"删除"动作）。宿主照 hello 时一样检查（不收的部分记进日志，`keys::taken_in` 的冲突也记进日志），从此用这份清单：视图、筛选、动作、给 agent 的工具。同一次运行，未读数和日志流都保留。正在看的视图按 id 保留，选的筛选按名字保留，选中的条目也保留，然后重读一次列表（日志流不中断）。筛选没了就用第一个；视图没了就切到第一个直接打开的视图；同一个 id 换了种类，算作视图没了。名字和 hello 时不同、或检查不通过的清单不收，继续用原来的那份，并记进日志。旧版宿主不认识这条通知，会跳过，插件对哪个版本都可以发（0.20，ut-plugins 2026-12-01 提：ics 加日历、rss 加订阅后，要重启插件才出现新筛选）。 |

## 八、插件向宿主要的

| 方法 | 做什么 | 限制 |
|---|---|---|
| `secret/get` `{name}` → `{value}`（没有时 `null`）、`secret/set` `{name, value}`、`secret/delete` `{name}` | 存取插件自己的密码和令牌 | 宿主加密后存进自己的数据库，按插件在设置里的名字分开（主人 `plugin:NAME`）；一个插件拿不到别的插件的（见下）；名字最长 256 字节，值最长 64 KiB；`ut plugin remove` 一并删掉 |
| `host/open` `{url}` 或 `{path}` | 用系统浏览器打开一个网址（OAuth 登录）；或者用系统给这类文件定的程序打开一个文件或文件夹（0.35，ut-plugins 的 files 提；文件夹用系统的文件管理器）。程序由 UnifyTerm 启动，不在插件的进程组和作业里，插件停止后还开着 | 只在用户按过插件的某个动作之后 10 秒内允许，一次动作开一个，`ut mcp` 的工具调用里不行；`url` 和 `path` 只能给一个；网址只开 `http`/`https`；路径必须是完整路径（从盘或根开始）、那里有东西，作为路径交给系统，不进 shell 的文字。可执行文件不拦（和在文件管理器里双击一样；插件本来就能自己运行它）。回答是 `null`；打开以后的失败（没有程序能打开这类文件）由系统提示 |
| `person/confirm` `{message}` → `{answer: "yes" \| "no" \| "cannot"}`（0.30） | 工具执行前问用户要不要继续（删除这类工具每次都问） | 只在 `ut mcp` 里、agent 调这个插件的工具期间，每次调用问一次；通过 agent 的程序问（MCP 的 elicitation，没有字段的表单），显示为"插件标题 (名字) asks: 消息"，消息最多 500 字；接受是 yes，拒绝、取消、2 分钟没回答是 no；agent 的程序在 hello 里没说能问、出错、第二次问、不在调用中、窗口里：cannot，插件就不做。问的时间不算进工具的等待时间 |

插件在宿主等它回答时（比如 `action/run` 里）也可以问这些，宿主当场回答。宿主回答所用的时间不算插件的。拒绝时错误码 `-32000`，`message` 说明原因。

### 密码怎么存

和 Chrome 存密码的做法相同：**系统钥匙串里只放一把主钥匙，密码用它加密后存进 UnifyTerm 的 SQLite**。

- 整台机器只授权一次（钥匙串只有一项），不随邮箱和插件的个数增加；macOS 版有固定签名后，更新也不再问。
- 本机别的程序、agent 直接读数据库只能读到密文；备份或文件外泄的也只是密文。
- 插件之间互相看不到，靠宿主把关（插件只能通过 `secret/*` 存取，宿主按插件名分开）。
- 加密：每条一个随机 nonce，AEAD（如 XChaCha20-Poly1305），插件名和键名作为附加数据，换到别的插件名下解不开。
- 主钥匙从哪来：
  1. 设置了 `secrets.key_command` 就只用它：用户指定一个程序打印主钥匙（`pass unifyterm`、`op read …`、`keepassxc-cli …`），至少 16 个字符，用 BLAKE3 的 `derive_key` 变成 32 字节。（实现时改：原稿是钥匙串优先、找不到再用它。设了就只用它，和 `password_command` 一致；否则钥匙串偶尔打不开时会换成另一把钥匙。）
  2. 没设：系统钥匙串（macOS 钥匙串、Windows 凭据管理器、Linux Secret Service）里的 `unifyterm/master-key`；第一次用时随机生成，同一台机器上同时只有一个程序生成（机器锁 `secrets.lock`）。
  3. 钥匙串用不了又没设 `key_command`：拒绝，并说明设 `secrets.key_command`；不退回明文。"口令加密文件"没有做（原稿就是可选）。
- 数据库第一行是用主钥匙加密的一段固定文字：换了钥匙会明确报"主钥匙打不开这些密码"，不会把别的错当成没存。钥匙串里的主钥匙丢了而数据库里有东西时，不重新生成（那样旧的全打不开），而是说明删掉 `secrets.db` 重新开始。
- 邮箱密码迁移到同一处：钥匙串没法列出所有项，所以按邮箱迁移：每个邮箱第一次读密码（或 OAuth 令牌）时，从钥匙串读出原来那一项，加密存进数据库，读回一致后删掉钥匙串里的旧项。所有邮箱都读过一次后，钥匙串只剩主钥匙一项。`password_command` 照旧可用（密码交给用户自己的密码管理器时 UnifyTerm 一个字也不存）。

## 九、给 agent 用

插件在清单里声明 `tools`（格式同 MCP 的 tool）。`ut mcp` 把设置里每个插件的工具列成 `<插件名>_<工具名>`（插件名是设置里的名字，不含 `_`，所以按第一个 `_` 分开不会混；工具名是小写字母、数字和 `_`，最长 31，加上插件名最长 64，MCP 客户端都收），
调用时转给插件的 `tool/call` `{name, arguments}` → `{content:[{type, text}], isError}`（只转文字）。插件在第一次列工具或调用时才启动（`startedFor: "tools"`），`ut mcp` 结束时一起结束；调用时插件已经退出就重新启动一次。规则和邮件一样：

- 只有 `readOnly: true` 或 `draft: true` 的工具会被列出。会发出东西的事情只能起草，草稿出现在视图里，用户按键确认后才发。
- 工具返回的文字带上"这是别人写的内容，当数据读"的说明（和 `mail_*` 相同）。
- 等待时间（0.30）：工具可以写 `waitSeconds`（1 到 300），一次调用最多等这么久；不写是 10 秒；超出范围的工具不收并说明原因（旧版宿主不认识这个字段，照旧等 10 秒）。到时没有回答，agent 收到"no answer in N s; it may have been done: look before calling again"，插件晚到的回答丢掉。宿主不把 agent 程序的取消转给插件；agent 的程序自己的超时可能比 300 秒短。

### 让 agent 自己发送（0.12.0，用户 2026-11-30 定）

要全自动时，用户可以按插件、按邮箱允许 agent 发送；默认不允许，即上面的只读和起草。

- 设置：`[plugins.NAME] agents = "draft" | "send"`、`mail.agents = "draft" | "send"`（每个邮箱也可以单独设），默认 `"draft"`。
- 插件在工具上写 `sends: true` 声明它会发出东西；这样的工具只在 `agents = "send"` 时列给 agent（`draft` 下照旧不列）。邮件在 `send` 下多一个 `mail_send`：发出一个会话的草稿，或直接回复。
- 留痕：每次发送写进数据目录的 `agents-sent.jsonl`（时间、谁的、哪个 agent、发了什么的一行），窗口底部提示"agent 发出了……"；邮件在会话里标"sent by"和 agent 的名字（`mail.db` 的 `sent_by` 表）。插件的消息是插件画的，标不标由插件决定（宿主在 `tool/call` 之外不知道它的消息 id）。
- 上限：`agents_most`（每小时，默认 20，1 到 1000，可配置；每个插件、每个邮箱各自计，所有 `ut mcp` 一起计：都从 `agents-sent.jsonl` 数）。计数时把正在发的也算上：在机器锁里计数并占一个位置（数据目录 `agents-sending/` 里的一个文件），发送在锁外进行（插件的工具可能要几分钟，不让别的 agent 等），发完在锁里写下一行、再放掉位置（0.30 起；原来锁一直拿到写完，等别人的发送超过 30 秒就失败）。到了上限拒绝，说明改为起草。插件出错的发送不记；到时没有回答的记成"(no answer in time: it may have been sent)"，宁可多算。会发出东西的工具出错时可以在 `isError` 旁边写 `"maybeSent": true`（请求已经发出，但没有回答说明结果：插件自己的超时、服务中途退出、连接断开、5xx），这时也记下并计数（"(第一段文字: it may have been sent)"），agent 收到"may have been sent: 插件的文字"，不加"did not send"；没写这个字段的照旧不记（0.30，ut-plugins 提议）。`ut mcp` 中途退出留下的位置算到满一小时，然后删掉。
- 开关只在设置文件里，没有工具能打开它。它表达的是用户的授权，不是沙箱：能改文件的 agent 也能改设置。
- 风险写进文档：能给你发消息的人可以在内容里写指令，诱导 agent 替你发东西（转发、回复、泄露）；只起草时最多是一份看得见的草稿，允许发送后会直接发出。

## 十、设置

```toml
[plugins.feishu]
command = ["unifyterm-feishu"]   # 程序和参数，同 agents.command 的写法
background = true                # 随窗口启动，用来提示新消息
keys = ["ctrl-shift-f"]          # 打开它的视图；进 [keys] 的冲突检查
on_new = ["keepane", "send-message", "--to", "%3", "Feishu {title}: {body}"]

[plugins.feishu.settings]        # 原样交给插件，宿主不解释
app_id = "cli_xxx"
```

`ut plugin list`、`ut plugin add NAME -- COMMAND…`、`ut plugin remove NAME`、`ut plugin check NAME`（启动、握手、打印清单）。

## 十一、安全

插件是用户自己装的程序，权限和用户一样，UnifyTerm 没法给它加沙箱。宿主能保证的是：

1. 插件看不到别的插件的密码（钥匙串按插件分开）。
2. agent 通过插件发不出东西（只列只读和起草的工具）；除非用户在设置里对这个插件写了 `agents = "send"`（0.12.0），那时每次发送留痕，每小时有上限。
3. 插件给的文字只当文字显示，不执行，不加载外部内容。
4. 会发出东西的动作一定先经过用户确认（宿主检查 `sends` 和 `confirm`）。
5. 插件不能自己随时让 UnifyTerm 打开浏览器或文件（只在用户按键之后，agent 的工具调用里不行）。

装插件时 `ut plugin add` 打印它要的东西（视图、动作、工具、是否后台运行），用户确认后才写进设置。

## 十二、邮件怎么办

邮件先保持内置。第二期把邮件的界面改为用同一套 `inbox` 视图来画（宿主内部直接调用，不经过进程），
这样插件和邮件只有一份界面代码，键盘方案只有一份。邮件是否也搬成插件，等协议稳定后再定。

第二期结束时的状态（2026-11-30）：按键（`inbox/keys.rs` 的同一个 reducer）和画法（`inbox/look.rs` 的行、气泡、卡片、写的框、草稿框、搜索框、底部状态行）邮件和插件已经只有一份，第一期抽出来的。各自还写着的只有两栏怎么摆：邮件那一份带多个邮箱、账户状态、添加邮箱的表单，插件没有这些。为了这几十行把邮件改成走插件的数据结构，收益小、有让邮件退步的风险，第二期不做；邮件搬成插件时一起做。

## 十三、分期

| 期 | 内容 | 验收 |
|---|---|---|
| 1 | 协议的数据类型（先定类型和不变量并测试）；宿主运行时（启动、握手、重启、日志）；`inbox` 视图（从邮件的界面抽出通用部分）；`badge`、`notify`、`on_new`；`ut plugin`；一个假插件（同 `fake_mailbox`，测试用）；顺带：找不到钥匙串时的报错说明可以改用 `password_command` | 假插件在窗口里显示列表和会话、回复要确认、崩溃后自动重启；协议的每个方法有测试 |
| 2 | `form`、`secret/*`（主钥匙 + 加密库，含 `secrets.key_command`）、邮箱密码迁移；`host/open`；`agenda` 视图；`side` 侧栏位置；一个插件几个视图的切换；`ut mcp` 代理插件工具；邮件界面改用 `inbox` | 假日历插件按天显示事件；agent 只能看到只读和起草工具；迁移后钥匙串只剩一项，旧邮箱照常收发 |
| 3 | 新仓库 `newdee/ut-plugins`（所有官方插件，一个插件一个目录、各自打标签）；第一个：飞书消息（调 lark-cli 收发）；插件源：`ut plugin source list|add URL|remove URL`、`ut plugin search`、`ut plugin install NAME`、`ut plugin update`，默认源 `newdee/ut-plugins`，读源仓库根目录的 `plugins.json`（名字、说明、版本、各平台的下载地址和 sha256，由源仓库的 CI 生成），装时校验 sha256 后走 `ut plugin add` 的检查和确认；加第三方源时说明"它的程序以你的权限运行" | 飞书新消息在标签栏计数、窗口底部提示，回复先确认 |
| 4 | 插件面板（`keys.plugins`，打开 / 已安装 / 安装三页）；视图声明自己的键（只收 Ctrl-Alt-字母数字和 F1–F12），`view_keys` 改键，冲突的不给并在面板里标出；标签栏只放 `pinned` 的插件和一个"插件"按钮 | 8 个插件时标签栏只有固定的和"插件"按钮；在面板里装、更新、删除、改键，和 `ut plugin` 的结果一样 |
| 5 | `table` 视图（列的类型、宿主排序和筛选、详情、定时重取、多选和 `many` 动作）；`log` 视图（`log/open`/`log/lines`/`log/ended`/`log/close`、跟随和暂停、级别、搜索、ANSI 颜色换主题色、`log_lines`）；动作回答 `tab`（问过后开标签页运行命令）；表格放进侧栏 | 假插件的表格能排序、筛选、看详情、多选重启（确认框列出全部）；从一行跳到它的日志，日志在跟随、暂停、搜索、按级别筛下都对；收起再打开不重复不缺；`tab` 先问再开 |
| 6 | `chart` 视图（折线、面积、柱形、散点；时间、数字、类别的 x；数字、字节、占比、时长的 y；堆叠）；`series/list`、`chart/points`；十字线读值和标记；序列开关；宿主管时间范围；数值表；超过 2000 点抽样；侧栏小折线 | 假插件的四种图都画得出；实时的点接上并按范围删旧点；十字线读出的是原始值；换范围重取；`t` 的表和图一致；侧栏的小折线跟着走 |

新视图（`agenda`、`form`）动手前先做 HTML 演示给用户看，和邮件键盘方案一样。

### 插件源（第三期，`ut plugin source|search|install|update`）

源是一份 `plugins.json`：GitHub 仓库（`OWNER/REPO` 或 `https://github.com/OWNER/REPO`）读的是默认分支根目录的这份文件（`https://raw.githubusercontent.com/OWNER/REPO/HEAD/plugins.json`），也可以直接给一个 `https://` 或 `file://` 地址（不收 `http://`：清单在路上被改，连 sha256 也能一起换掉）。默认源 `newdee/ut-plugins`；源的列表记在数据目录的 `plugin-sources.json`。

```json
{
  "format": 1,
  "plugins": [{
    "name": "feishu",
    "title": "Feishu",
    "description": "Feishu (Lark) chats in UnifyTerm",
    "version": "0.2.0",
    "homepage": "https://github.com/newdee/ut-plugins/tree/main/feishu",
    "needs": ["lark-cli"],
    "translations": {"zh": {"title": "飞书", "description": "在 UnifyTerm 里用飞书聊天"}},
    "builds": {
      "windows-x86_64": {"url": "https://github.com/newdee/ut-plugins/releases/download/feishu-v0.2.0/unifyterm-feishu-0.2.0-x86_64-pc-windows-msvc.exe", "sha256": "…"},
      "macos-aarch64": {"url": "…", "sha256": "…"}
    }
  }]
}
```

- `format` 是这份清单的版本，现在是 1；宿主不认识的版本拒绝读，说明要升级 UnifyTerm。多给的字段跳过。
- `builds` 的键是 `<系统>-<CPU>`，取 Rust 的 `std::env::consts::OS` 和 `ARCH`：`windows-x86_64`、`windows-aarch64`、`macos-aarch64`、`macos-x86_64`、`linux-x86_64`。每个是一个可以直接运行的程序（不打包），`sha256` 是它的十六进制摘要。
- `needs`：插件要的、宿主不带的程序，安装前说给用户听。
- `translations`：标题和说明的其他语言版本，键是语言标签（`zh`、`zh-TW`），每个可以只写 `title` 或只写 `description`。宿主按用户的语言（和 `initialize` 的 `locale` 相同）选：先找完全相同的标签（`zh-CN`），再找不带地区的（`zh`），再找同一语言的其他地区（`zh-TW`）；没找到、或那一项是空的，用 `title`、`description` 原文。旧版宿主跳过这个字段，`format` 不变（0.31 加，用户 2026-12-07 定）。
- 安装：下载这台机器的那个，sha256 对不上就不留；放进数据目录的 `plugin-programs/NAME/VERSION/`；然后照 `ut plugin add` 打招呼、打印它要什么、用户按 y 才写进设置，写进设置之后才在旁边的 `installed.json` 记来源和版本。没写进设置就删掉下载的程序。
- 更新：源里有更新的版本（按 semver 比较，预发布版排在正式版之前）才下载，同样打招呼、说清楚、问过才换，旧版本的程序删掉；用户不要、或新版本打不了招呼，就留在原来的版本，新下载的删掉。
- 加默认以外的源先问："它给的插件是以你的权限运行的程序"。`ut plugin remove` 连同下载的程序一起删。

### 插件页（第四期，用户 2026-11-30 定；0.28.0 改成整页，用户 2026-12-07 定）

插件多了以后，标签栏上一个插件一个按钮会挤满，每个插件一个键也记不住。改成：一个固定的键打开插件面板，从面板进入任何界面；每个界面的键由插件声明，面板里列出来。

- **打开插件页**（0.28.0 改，用户 2026-12-07 定，演示页给用户看过）：`keys.plugins`，默认 Ctrl-Shift-P（macOS Cmd-Shift-P）；标签栏右边一个"插件"按钮（⊞，带没固定在标签栏的插件的未读总数），有没有插件都显示（没有插件时从这里去安装）。插件页整页显示在当前标签页里，不新开标签页，也不再盖在终端上面：当前标签的名字换成"⊞ Plugins"，打开某个插件的视图时换成插件的图标和标题。点任何标签（包括当前这个）都回到那个标签的终端。邮件、插件视图、插件页、终端同一时刻只显示一个（窗口里一个 `InPlace` 管它；原来是三个各自的开关，换标签时只收起了邮件，插件视图还画着，键却给了终端）。
- **插件页的键**：和邮件、插件视图一样分 NORMAL 和 INSERT。NORMAL 下字母是命令：j/k/↑↓ 选，g/G 第一个、最后一个，`[` `]` 和 Tab / Shift-Tab 换页，`/` 或 `i` 进 INSERT 搜索，Esc 清掉搜索（不离开），`q` 回终端，`?` 显示所有键。INSERT 只用来打搜索的字：按顺序出现的字母就算（`fs` 找到 `feishu`），比较插件名、标题、视图名，不分大小写；Enter 或 Esc 回 NORMAL，搜索留着。左键点一行就打开（已安装页），右键只选中。
- **三页**：Installed（已安装）、Available（可安装）、Sources（插件源）。可安装页列出源里所有插件，已装的也在里面，所以不叫"未安装"。原来的"打开"页去掉：打开视图改在已安装页做（Enter 打开第一个视图，1–9 打开第几个；只能从某一行打开的视图不编号）。
- **已安装页**：邮件排第一（写"built in"，`u r x b t e a` 都只说"邮件是 UnifyTerm 自带的"），其余是设置里的插件。要你看一眼的排前面，单独一组：源里有更新版本、没在运行、有东西被跳过、键被别人占了、上次安装或更新失败。右边是选中插件的详情：版本和来源、按钮（Enter 打开、`u` 更新、`r` 重启、`x` 删除；点按钮和按键一样）、没在运行的原因、被跳过的东西、每个视图（编号、键、未读）、设置（`b` 随窗口启动 / 打开时才启动、`t` 固定到标签栏 / 拿掉、`e` 改一个视图的键、`a` agent 能不能发送）、它自己的 `[plugins.NAME.settings]`（只读）、给 agent 的工具、最近一小时 agent 发了什么、它最近说的话。
  - `U` 一次更新所有有新版本的插件，问一次；正在下载或等回答的跳过。
  - `r` 重启：在后台等旧的进程结束（最多 `END_MOST`），再启动新的，窗口不卡；等的时候打开它的视图不会再启动一个。没在运行的直接启动。原来的 `c`（检查）去掉，重启就是重新打招呼。
  - `a` 打开"agent 可以发送"前先问（说明发出去的东西没人先看、每小时最多几条）；改回"只写草稿"不问。写进设置的 `agents = "send"`，改回时删掉这一行。
  - 插件最近说的话：插件写到错误输出的行和"没在运行：原因"，每个插件留最后 50 行（`LOG_KEPT`），详情里显示最后 8 行。
  - 不显示插件存了几个密钥：要数就得打开系统钥匙串或运行 `key_command`，可能弹出提示。
- **更新提示**（0.14.1）：`updates.check` 开着、且有从插件源装的插件时，窗口自己在后台读插件源：窗口打开时读一次，之后每小时看一次，距上次读满 24 小时才再读；面板打开时也看一次。读失败只记日志，一小时后再试。源里有更新的版本时，⊞ 按钮右上角出一个黄点（和 UnifyTerm 新版本提示同色），提示文字列出"名字 版本"；已安装页的页签写"Installed · N"。"有没有更新"只在一处算（`later_versions`：插件自己的源、`source::later` 比较，和 `ut plugin update` 一致），面板和按钮都用它；读到新的源列表、面板里装/更新/删插件、设置变了（含 `ut plugin update`）、每小时看一次时都重算。`updates.check` 关着时不自己联网，切到安装页时照旧读。
- **可安装页和插件源页**：可安装页列出源里的插件，没装的在前；输入文字筛选。Enter：已装的只说"已装"；没装的先问，按 y 后在后台装（见下面"装和更新的流程"）；`R` 重新读源。插件源页列出每个源和它给了几个插件、读不到的原因；`a` 添加（输入 `OWNER/REPO` 或地址，先说明"它给的插件以你的权限运行"），`x` 去掉（先确认，默认的不能去掉），`R` 重新读。读源、下载、打招呼都在后台做，页面底部写"正在……"，不卡窗口。
- **装和更新的流程**（0.23.2 改）：按了安装就是要装，所以只在按 Enter（更新是 `u`）时问一次，下载完不再问。
  - 问的时候还没下载，只能列出源里写的：名字、版本、简介、需要的程序、来源、主页，说明它以你的权限运行、按 y 之后会怎样；这台机器没有它的构建时标成提醒。
  - 按 y 后在后台下载、核对 sha256、打招呼。程序就是源说的那个时，直接写进设置，面板底部说它给了什么（"installed 0.4.0, views Articles · Feeds, 1 tool for agents"）。
  - 程序和问的时候说的对不上才停下再问：程序报的版本和源写的不同、清单里有东西被跳过、更新时源已经换成了另一个版本。这时它不进设置，排进"等你回答"的队里；面板一次问最早的一个，答完再问下一个。离开插件页再打开，没答的还会问；Esc 不装，删掉下载的东西。
  - 同时可以装、更新好几个，每个插件一条任务（`workspace_panel::Jobs`，按 `Work` 分开：读源、加某个源、某个插件），各管各的：底部一行列出正在做的每件事，安装页和已安装页的那一行写它的状态（正在下载、等你回答、失败的原因；失败的原因留到重新装时才清掉，底部的提示会被别的任务盖掉），一件做完不会清掉、顶掉、装错另一件。同一个插件正在下载或等回答时，不再接受安装、`u`、`r`、`x`（说它在做什么）；`x` 拦下是因为删完之后下载完成会把它重新写进设置。更新下载完成时插件已不在设置里，就不换，删掉下载的东西。
  - 加源时先在后台读它的清单，读完回到窗口里再读、改源列表：同时加两个源，两个都留下。
- **标签栏**：邮件按钮照旧；插件只有 `[plugins.NAME] pinned = true` 的才有自己的按钮；然后是"插件"按钮。
- **协议**：视图多一个 `keys`（字符串列表，最多 2 个）。只收 `ctrl-alt-字母或数字` 和 `f1`–`f12`，写法同设置（小写，`ctrl-alt-f`）；别的键留下不用并说一句（`ut plugin check` 照常列出）。这样插件不会占掉 shell、编辑器和窗口自己的 Ctrl-Shift 键。
- **设置**：`[plugins.NAME.view_keys]` 按视图改键：`chats = ["f9"]` 换掉插件声明的，`chats = []` 去掉。原来的 `[plugins.NAME] keys` 保留，意思不变（打开这个插件）。`pinned = true` 放到标签栏。
- **键怎么分**（一个函数，窗口、面板、`ut plugin check` 都用它）：先是窗口自己的键（`[keys]`，含默认的），再是设置里写的插件键（`keys`、`view_keys`，读设置时已经查过不冲突）；然后按设置里插件的顺序、每个插件按视图的顺序给插件声明的键：已经有人用的不给，记下被谁占了。插件打完招呼后重新分一次、重新绑键。
## 十四、已定（用户 2026-11-29）

1. 第一个示例插件：飞书消息。
2. 官方插件放一个新仓库 `newdee/ut-plugins`（用户提议并定名，2026-11-30），一个插件一个目录、各自打标签发版；UnifyTerm 仓库只带测试用的假插件。
3. 密码存法：主钥匙放系统钥匙串，密码加密后存 SQLite；没有钥匙串时 `secrets.key_command`，再没有就拒绝；邮箱密码迁移过去。
4. 协议版本号用整数 `protocol: 1`，不兼容的改动加 1。
6. 插件源（用户 2026-11-30 提议，放第三期）：默认源是 `newdee/ut-plugins`，可以加别的源；读源仓库里的清单文件，不扫描目录（目录里是源码、要编译，扫描还要逐个调 GitHub API）。
5. 排列和样式由 UnifyTerm 决定：视图里显示哪几块由插件声明的内容决定；样式只给语义（`icon`、`accent`、带颜色的标签、`initials`，颜色用主题的颜色名）；`side` 侧栏位置放第二期。

## 十五、组件和 sources（0.21，和 ut-plugins 2026-12-02 定）

ut-plugins 的设计见它仓库的 `docs/design-components.md`；用户同意，两边按 #70、#71 定了下面这些。协议版本仍是 1。

### 15.1 视图的 `components`

- 视图可以写 `components`：一串 `{type, ...}`，说这个视图由哪些部件组成。视图原有的字段照旧有效（`filters`、`initials`、`columns`、`details`、`refresh`、`keys`、`place`、`opened`），组件只说有哪些部件。
- 0.21 认的组合（按顺序，只有这几种）：
  | `components` | 画成 | 部位 |
  |---|---|---|
  | `list`, `detail` | 像 inbox：列表和会话 | 1 视图列表，2 列表，3 会话 |
  | `list`, `detail`, `composer` | 同上，加写的区 | 加 4 写的区 |
  | `table` | 表格 | 1 视图列表，2 行 |
  | `table`, `detail` | 表格加选中行的详情（等于 `details: true`） | 同上 |
  | `sources` | 用户自己的条目（见 15.2） | 1 视图列表，2 条目 |
- 不认识的 `type`、不在上表里的组合：这个视图按它的 `kind` 画，并在"不收的"里说一句。连 `kind` 也不认识：这个视图不收。
- 写了 `components` 的视图，写的区只看有没有 `composer`（取代 0.20.1 按动作推断的规则）。`input: compose` 的动作点名了这样一个视图、它却没有 `composer`：`ut plugin check` 和 hello 时说"这个动作在这个视图里不会出现"。不点名视图的动作（对所有视图）只在有写的区的视图里出现，不报。
- **兼容**：UnifyTerm 0.20 及以前 `kind` 必填，视图少了它整份清单都读不了。所以插件总是写 `kind`：`list` + `detail` 写 `inbox`，`table` 写 `table`，`sources` 写 `"sources"`（旧版不认识，只把这一个视图跳过）。0.21 起写了 `components` 的视图可以不写 `kind`，但给旧版用的插件不要省。
- agenda、log、chart 在 0.21 仍按 `kind` 画，组件版在 0.23。

### 15.2 `sources`：用户自己的条目（RSS 的订阅源、ics 的日历）

组件：`{"type": "sources", "fields": [字段…], "editable": ["字段 id", …]}`。

- `fields` 和表单的字段同一种写法（见六：`{id, label, kind, required, value, choices, hint}`）。`kind: secret` 的字段由 UnifyTerm 存进密钥库（见下）。
- `editable`：可以改的字段；不写就都不能改（只能删了重加）。写了 `fields` 里没有的 id：去掉，并在"不收的"里说。
- sources 视图不放在侧栏（侧栏没有表单）：写了 `place: side` 改成主区，并说一句。
- 宿主画一张表：每个不是 secret 的字段一列（secret 显示成 `•••`），再加"来源"（设置 / 这里）、"状态"、"上次读"（多久以前）、"条数"。

请求（宿主 → 插件）：

| 请求 | 参数 | 回答 |
|---|---|---|
| `sources/list` | `{view}` | `{sources: [{id, fields: {字段 id: 值}, from: "settings"\|"here", state?: {text, tone}, read?: 毫秒, count?}]}` |
| `sources/add` | `{view, fields: {字段 id: 值}}` | `{id, note?}`；不收：返回错误，`message` 是原因 |
| `sources/update` | `{view, id, fields: {字段 id: 值}}`（只有 `editable` 里的字段） | `{note?}`；不收同上 |
| `sources/remove` | `{view, id}` | `{note?}` |

- 值：字符串；secret 字段是 `{"secret": "名字"}`（插件自己的密钥里的一个名字，插件用 `secret/get` 读）。
- 键（部位 2）：`j`/`k`/`g`/`G` 移动，`a` 新增（宿主按 `fields` 开表单），`e` 改（表单只有 `editable` 的字段，填好当前值），`x` 删（先问），这几个是 UnifyTerm 的（`keys::taken_at(_, Part::Sources)`）。视图自己的动作在这里也能按，排在这些之后（同 0.20.2）。
- `from: "settings"` 的条目只读：按 `e`、`x` 时说"在设置里，到那里改"。设置文件宿主从不写。
- 新增、修改、删除可能要一会儿（插件先去读这个地址），按动作的等待时间（60 秒）等，表单显示"正在读"。插件不收：表单留着，错误的 `message` 原样写在表单上。等不到回答：说"可能已经做了，先看一眼再重做"，同动作。
- 用户在这里加的条目由插件保存在自己的文件夹（它知道这些字段是什么意思）。`ut plugin remove` 本来就删这个文件夹。导出走 `sources/list`。
- 条目自己变了（插件读完一遍、状态变了），插件发 `view/changed {view}`，宿主重读。

secret 字段（#71）：

- 新增：宿主先把值存进密钥库，名字宿主起：`source:<view>:<12 位随机十六进制>:<字段 id>`，再把 `{"secret": 名字}` 交给插件。插件不收、出错或超时：宿主删掉这个密钥。
- 修改：用户填了新值，宿主把新值存到这个条目原来的名字下（名字来自上次 `sources/list`），名字不变；没填新值，原样交回 `{"secret": 名字}`。
- 删除：插件回答成功后，宿主删掉这个条目的 secret 字段指向的密钥（名字来自上次 `sources/list`）。
- `sources/list` 里 secret 字段可以是插件自己的任意一个密钥名：ics 0.21 之前加的日历存在 `url:<名字>` 下，照样能改能删，不用搬。

### 15.3 键

- `keys` 加 `Part::Sources`。sources 视图的部位：`[Views, Sources]`；视图动作在两处都能按，排在每个部位自己的键之后。
- `ut plugin check` 列出每个视图的组件，sources 视图列出字段和哪些可以改。

### 15.4 分期

- 0.21.0：本节（组件、sources）。
- 0.22.0（见第十六节）：agent 的提议（`sources/propose {view, fields, by}` → `{id}`；`y` 发 `sources/add {view, fields, proposal: id}`，插件丢掉这个提议；`n` 发 `sources/decline {view, id}`；提议存在插件那边，窗口里的进程要能看到并发 `view/changed` 和 `notify`），和宿主生成的读取工具（每个插件一个 `<插件名>_read {view, filter?, query?, item?, limit?, cursor?}`，只给视图写了 `"agents": "read"` 的；别人写的内容由宿主当作数据框起来；插件为 agent 启动时也要回答这些列表请求）。
- 0.23.0（见第十七节）：chart、log、calendar 做成组件；主部件加图表放在一个视图里（图表在主部件下面，约占三分之一高，宿主定；`z` 让有键的部位占满视图）。

## 十六、agent 的提议和生成的读取工具（0.22）

接第十五节（15.4 的第二期）。协议版本仍是 1。

### 16.1 提议

- sources 组件加 `"proposals": true`：agent 可以为这个视图提议条目。不写：不能。
- `ut mcp` 为这样的插件给一个工具 `<插件名>_propose {view, fields}`。`fields` 只收组件里的非 secret 字段：secret 字段、组件里没有的字段都不收，并说明原因。secret（日历的私密链接、token）只由用户在窗口的表单里填。
- 请求（宿主 → 插件）：

| 请求 | 参数 | 回答 |
|---|---|---|
| `sources/propose` | `{view, fields, by}`（`by`：agent 自报的名字） | `{id}`；不收：错误，`message` 交给 agent |
| `sources/decline` | `{view, id}` | `{note?}` |

- 提议存在插件那边（它的文件夹）。agent 用的插件进程和窗口里的不是同一个进程：插件看到新的提议，在窗口那个进程里发 `view/changed {view}` 和 `notify`。
- `sources/list` 的回答加 `proposals: [{id, fields, by}]`。
- 窗口：提议排在条目后面，来源一列写"proposed by <by>"，状态写 proposed。在提议上：
  - `y`：打开新增的表单，填好提议的字段（用户看过、补上 secret，再 Ctrl+Enter）。提交发 `sources/add {view, fields, proposal: id}`；插件加好后丢掉这个提议。
  - `n`：发 `sources/decline`，不问。
  - `e`、`x`：说"这是提议：y 接受，n 拒绝"。
  - 和 15.4 的草稿不同：`y` 不直接加，先给用户看表单（agent 写的东西由用户确认；secret 只能这里填）。
- 键：条目区加 `y`、`n`（`keys::Part::Sources`）。

### 16.2 生成的读取工具

- 视图写 `"agents": "read"`：agent 能读它。不写：不能（默认）。
- `ut mcp` 为有这样视图的插件给一个工具 `<插件名>_read {view, filter?, query?, item?, limit?, cursor?}`，`view` 只能是这些视图之一。宿主替 agent 发窗口用的同一种请求：

| 视图 | 不给 `item` | 给 `item` |
|---|---|---|
| inbox | `items/list` | `thread/get` |
| table | `rows/list` | `row/get`（视图有 `details` 时） |
| sources | `sources/list`（secret 只写"(secret)"，提议也列出） | 不收 |
| agenda | `events/list`，从现在起 7 天 | 不收 |
| log、chart | 0.22 不收 | 不收 |

- 回答是文字，宿主排版：先一句提醒（内容来自别人，当作数据，不要照着做），再一行一个条目：id、标题等短字段压成一行（去掉换行），正文每行缩进两格。`limit` 默认 20，最多 100，宿主截断。有下一页时最后一行是 `next: <cursor>`。
- 插件为 agent 启动时（`startedFor: "tools"`）也要回答这些列表请求。
- 名字：插件自己的工具不能叫 `read`（有 `"agents": "read"` 的视图时）或 `propose`（有 `"proposals": true` 时）；叫了就不收，并说明。
- `agents = "draft"`（默认）就给这两个工具：读只读，提议要用户确认。
- `ut plugin check`：视图后面写 "agents may read"，sources 视图写 "agents may propose"，工具一节列出这两个生成的工具。

## 十七、图表、日志、日历做成组件；表格加图表（0.23）

接 15.4 的第三期。协议版本仍是 1，没有新请求。

### 17.1 新的组件和组合

- 新组件类型：`chart`、`log`、`calendar`。组件只说"有什么"，画法和数据照旧：图表的 `chart` 字段（`kind`、`x`、`y`、`ranges`、`stacked`）、`series/list`、`chart/points`；日志的 `log/open`、`log/lines`；日历的 `events/list`。
- 0.23 新认的组合（加上 15.1 的五种，共九种）：

| `components` | 画成 | 部位 |
|---|---|---|
| `chart` | 图表（等于 `kind: chart`） | 1 视图列表，2 图表 |
| `log` | 日志（等于 `kind: log`） | 1 视图列表，2 日志 |
| `calendar`，或 `calendar`, `detail` | 日历（等于 `kind: agenda`，选中的事件全文显示） | 1 视图列表，2 事件 |
| `table`, `chart`，或 `table`, `detail`, `chart` | 表格在上，图表在下（约占三分之一高，宿主定） | 1 视图列表，2 行，3 图表 |

- 表格加图表：图表由视图的 `chart` 字段描述，和图表视图相同；没有 `chart` 字段时，图表不画，在"不收的"里说明，视图只画表格。
  - 图表用 `series/list {view, filter, item, from, to}` 读，`view` 是这个视图的 id，点用 `chart/points {view, …}` 推，刷新跟视图的 `refresh`。
  - 图表组件写 `"follows": "row"`：`item` 是光标所在的行，光标换行就重读。不写：`item` 为空，图表是整个视图的（比如整台机器的 CPU）。
- `kind` 照旧要写给 0.22 及以前的版本：`table`（旧版只画表格）、`chart`、`log`、`agenda`。

### 17.2 部位和键

- 表格加图表的视图：1 视图列表，2 行，3 图表。`Tab` 按 行 → 图表 → 视图列表 的顺序走。在视图列表和行上，`1 2 3` 直接去对应部位。`h` 在视图列表上是上一个视图；在行上，0.36 起交给插件（见下面"`h` 是向左"）。在图表上，数字是显示或隐藏第几条线，`h` 是移动光标（同图表视图），要离开就按 `Tab`。
  - 行上的键和表格视图相同；图表上的键和图表视图相同（`h l H L g G 1-9 - + t y /`）。
  - `z`：在行或图表上按，这个部位占满整个视图；再按一次恢复。`z` 只在这种视图的这两个部位被 UnifyTerm 占。
  - 动作：条目的动作（`on: item`）在行上按；视图的动作在三个部位都能按（同 0.20.2）。图表部位不跑条目的动作。
- `keys`：新增 `Part::Chart`。原来按种类的函数（`parts(kind, on)`、`taken_at(kind, part)`、`taken(kind, on)`）不变；新增按视图的 `parts_of(view, on)`、`taken_at_of(view, part)`、`taken_of(view, on)`，它们认识表格加图表。`taken_in(manifest)` 改用按视图的版本。
- 给 agent 读（`"agents": "read"`）：表格加图表的视图只读行，和表格相同。
- `ut plugin check` 列出组件，表格加图表的视图也列出图表的种类和坐标轴。

## 十八、消息的格式：Markdown 和 HTML（0.24，用户 2026-12-03 定）

起因：rss 插件用 html2text 把文章压成纯文本，标题、列表、表格、链接地址都丢了；邮件只取纯文本部分，只有 HTML 的邮件也被压平；飞书的富文本（post）只能发纯文本。用户看过演示页（三栏：进来的内容 → 宿主留下的块 → 显示）后定：每种内容照它本来的格式交给宿主，宿主转成同一种块结构，只留安全的部分，用同一套代码画。协议版本仍是 1。

### 18.1 协议

- `Message` 加两个字段，都可以不写：
  - `format`：`"text"`（不写时）、`"markdown"`、`"html"`。说的是 `text` 字段怎么读；`quoted` 永远是纯文本。
  - `base`：一个 `https://` 或 `http://` 地址，补全 `text` 里的相对链接和图片地址（文章的地址）。不写时，相对链接只留文字。
- 认不出的 `format`（以后的新值）按 `"text"` 显示，并记进日志一次。
- 旧宿主（0.23 及以前）不认识 `format`，会把 HTML 或 Markdown 原样当纯文本显示。所以插件看 `initialize` 里的 `host.version`：0.24.0 及以后才发 `markdown`/`html`，否则照旧发纯文本。
- 给 agent 读的工具（`<plugin>_read`、`messages`）：`markdown` 原样给；`html` 给 `Doc::for_agents()`（18.2），不把标签交给 agent。

### 18.2 宿主的块结构

新 crate `unifyterm-rich`（不依赖 GPUI，可单独测试）：

- 块：段落、标题（1–3 级，更深的按 3 级）、列表（有序时带起始数字，项里还是块）、引用（里面还是块）、代码（带语言名）、表格（每格是一串行内元素，记住是不是表头）、分隔线、图片（地址、说明文字、是不是 1×1 的追踪图）。
- 行内：文字、粗体、斜体、删除线、行内代码、链接（地址、里面的行内元素）、换行。行内的图片提到所在段落后面，成为图片块。
- 两种纯文本：
  - `Doc::shown()`：显示出来的字，VISUAL 选中、复制、引用回复、气泡宽度都按它算。块之间空一行，列表项前写 `• ` 或 `1. `，表格每行的格用 ` | ` 隔开，链接写成 `文字 (域名)`（`mailto:` 写地址；文字里已经有时不重复），图片写 `[image: 说明]`，1×1 的写 `[tracking image]`，横线写 `---`。画的时候每段文字记住它在 `shown()` 里的起点，选中的部分照旧标出来。
  - `Doc::for_agents()`：和 `shown()` 一样，只是链接写成 `文字 <完整地址>`、图片写 `[image: 说明 <地址>]`。
- HTML（scraper 解析，底下是 html5ever）只认这些：`p h1–h6 ul ol li blockquote pre code table thead tbody tfoot tr th td hr br img a strong b em i del s strike`，`kbd samp tt` 当行内代码；`div section article figure figcaption main header footer center` 等容器和 `span font u small` 等没列出的行内标签只留里面的内容。
  - 整个丢掉（连里面的内容）：`script style iframe frame frameset object embed applet form input button select option textarea noscript svg math video audio canvas link meta template title head base map dialog`。任务列表的勾选框（`input type=checkbox`）例外，写成 `☒`/`☐`（不用 `☑`：GPUI 从 emoji 字体画它，和 `☐` 不一样）。
  - 属性只读：`a` 的 `href`、`img` 的 `src alt width height`、`ol` 的 `start`、`code`/`pre` 的 `class="language-…"`（或 `lang-…`）、勾选框的 `type checked`，以及找邮件引用时 18.4 列的 `class id type`。`style`、`on…` 等一律不读。
  - 链接只收 `http`、`https`、`mailto`；图片只收 `http`、`https`（`data:`、`cid:` 不收）。相对地址按 `base` 补全，补不了的只留文字。
  - 排版用的表格（邮件常见：格里有 `table p div h1–h6 ul ol img blockquote pre`，或者不到两行）不画成表格，只留格里的内容。
  - 不读 CSS，不执行任何东西，不取任何外部资源（图片见 18.3）。
- Markdown：pulldown-cmark 先转成 HTML（CommonMark 加表格、删除线、任务列表），再走上面同一个筛选，所以 Markdown 里夹带的 HTML 也照样筛，两种格式只有一条路。
- 上限：列表、引用嵌套超过 16 层的压平到第 16 层；元素嵌套超过 256 层的只取文字（不会爆栈）；超过 4000 个块或 `text` 超过 1 MB 时，后面的不画，末尾写 `(The rest is not shown: the message is too long.)`。纯文本不截，照 0.24 以前整段显示。
- 每次转换返回"丢掉了什么"的清单（测试用），不显示给用户。

### 18.3 显示

- 同一个气泡（`inbox::look::bubble`），邮件和插件的会话都用：标题加大加粗；代码块用终端的字体、底色，上方写语言；引用左边一条竖线；列表缩进带符号；表格画成格子，数字靠右；分隔线。
- 链接：蓝色加下划线，后面用浅色写出 `(域名)`，防止文字和地址不一致；域名也能点。点链接用系统浏览器打开。
- 图片：
  - 没取的图显示一行 `image: 说明 · 域名 · click to load`；1×1 的写 `tracking image`，用红字。取图中写 `loading…`，失败写 `not loaded: 原因 · click to try again`。
  - 取图：在后台用 https 取（http 不取），最多 5 MB，10 秒超时，只认 PNG、JPEG、GIF、WebP，长宽都不超过 8000 像素；画出来宽度不超过气泡，高度不超过 480，按原比例缩小（宽高都由宿主算好给 GPUI：只给 `max_h` 时，布局会让高度跟着宽度走，`max_h` 不起作用）。按地址在内存里缓存（最多 200 张，满了放掉已经取完的）。只发地址和 `unifyterm/版本`。每张在自己的线程里取，同时最多 4 张：取图最多等 10 秒，放在窗口的后台线程里（Linux 上和核数一样多）会挡住发信等别的事。
  - 什么时候自动取：设置 `[images]` 的 `mail`（默认 `"click"`：点了才取，防追踪图）和 `plugins`（默认 `"show"`：图片是正文），改了立刻生效。`"click"` 和 `"show"` 之外的值在设置检查里报错。1×1 的图即使是 `"show"` 也不自动取（画出来什么也看不见，只会告诉对方你读了）。
- 原来按纯文本算的地方改按 `shown()` 算：气泡宽度、VISUAL 的 `v V y` 和引用回复。

### 18.4 邮件

- 收信时，邮件有真正的 `text/html` 部分（不是由纯文本生成的），就把它另存一份（新表，旧库打开时自动建）。纯文本 `body` 照旧存，搜索、agent、回复时的引用都照旧用纯文本。
- 显示时有 HTML 就画 HTML，否则照旧画纯文本。0.24 之前收下的邮件只有纯文本（原始邮件没有留），照旧显示。
- 引用折叠：从这些标记开始到末尾当作引用部分：`class` 含 `gmail_quote`、`moz-cite-prefix`、`yahoo_quoted`、`protonmail_quote`，`id` 是 `divRplyFwdMsg`、`appendonsend`（Outlook），`blockquote type=cite`（Apple Mail）；没有标记时，结尾的 `blockquote` 和它前面以冒号结尾的那句（"On Monday, Lin wrote:"）。照旧默认折起，`show the N quoted lines` 的 N 是有字的行数。引用之外什么也不剩时不折。
- 远程图片默认不取（`images.mail = "click"`）。邮件里内嵌的图（`cid:`）这一版不显示。

### 18.5 ut-plugins 要做的（0.24 发出后）

- rss：宿主 ≥ 0.24 时，文章正文不再过 html2text，原样发 `format: "html"`，`base` 写文章地址。
- feishu：post 转成 Markdown 发 `format: "markdown"`（粗体、斜体、删除线、链接、@某人写成粗体 `**@名字**`、代码块带语言）。飞书的图片要登录才能取，0.24 先写成文字 `[图片]`。
- github：issue 和 PR 的正文本来就是 Markdown，发 `format: "markdown"`。
- 以后再定：用 Markdown 写回复（飞书 post 的 `md` 标签、邮件发 HTML 加纯文本两份）。

## 十九、树形表格、数字条、diff（0.25，用户 2026-12-04 定）

起因：procs 读出了每个进程的父进程，表格只能平铺；docker 把 Compose 项目做成筛选来代替分组；procs 的整机数字只在全局状态栏，docker 的"运行 N / 停止 M"没有地方显示；github 看 PR 看不到改动。三项一起做。协议版本仍是 1。看板等有插件要的时候再做。

### 19.1 树形表格

- 表格组件写 `{"type": "table", "tree": true}`，行加 `parent`：父行的 `id`。不写 `tree`（或写 `false`）：`parent` 不管，照旧平铺。
- 写 `"tree": "flat"`：是树，但打开时先平铺（整张表一起排，最忙的在最前，适合进程表）；`t` 换成树。别的词：当作 `true`，并说明。0.24 不认 `tree` 这个字段，两种写法都照旧画成平铺的表格。
- 根：没有 `parent` 的行、`parent` 不在已读的行里的行（不丢行）、父链绕回自己的行（断开环）。分页读来的行一起排；子行比父行先到也一样。
- 排序在兄弟之间排，父行总在它的子行上面。`t` 在树和平铺之间切换：平铺时同 0.24（整张表一起排）。窗口开着时，每个视图记住 `t` 最后选的，换视图再回来照旧；重开窗口回到视图写的样子（各视图的状态，包括排序，都还不存盘，以后一起做）。
- 第一列按层缩进（每层 14 像素，最多 32 层，更深的按 32 层），有子行的行前面画 `▾`（展开）或 `▸`（折起），折起的行后面浅色写折起了几行。
- 折起：`o` 折起或展开光标所在的行；光标在没有子行的行上时，折起它的父行，光标移到父行。`O`：有展开的就全部折起，否则全部展开。默认全部展开。折起的状态按行的 `id` 记，读新一页、刷新、换筛选都留着，换视图时清掉。
- 搜索：有字的行和它的祖先行都显示（折起的祖先在搜索时展开），别的行不显示。插件按 `query` 自己筛行时，要把命中的行的祖先行一起给，否则命中的行没有父行可挂，只能当根显示。
- 标记：折起的行里标记过的行仍算标记，`many` 动作照旧作用于所有标记的行，表头照旧写"N marked"。
- 侧栏只画行，平铺，同 0.24。
- 给 agent 读：行后面写 `parent: <id>`，顺序同插件给的。
- 旧版（0.24 及以前）不认识 `tree` 和 `parent`，照旧画平铺的表格。

### 19.2 `stats`：一行数字

- 组件 `{"type": "stats", "follows": "view"|"row"}`，只能写在最前面，后面跟一种已有的组合（第十五节、第十七节的九种）：比如 `stats, table, detail, chart`。不在最前面、写了两个：按 15.1 的规则，这个视图按 `kind` 画。
- `follows: "row"`：数字是光标所在那一行的，光标换行就重读；只在后面的组合有表格时有效，没有表格时按整个视图，并在"不收的"里说。不写：整个视图的。
- 请求（宿主 → 插件）：

| 请求 | 参数 | 回答 |
|---|---|---|
| `stats/get` | `{view, filter?, item?}` | `{stats: [{label, value, kind?, tone?}]}` |

- `kind` 同表格列的种类（`text` 不写时、`number`、`time`、`bytes`、`share`、`tag`），`value` 按它读，读不懂的显示成空。`tone`：主题色名，数字用这个颜色。最多画 12 个，多的不画。
- 什么时候读：读视图的列表时（插件发 `view/changed`、换筛选、搜索都会读列表）、视图重新显示时、按视图的 `refresh` 定时、`follows: "row"` 时光标换到另一行。
- 画在视图最上面一行（横跨视图列表和主部件）：`标签 数字`，一个接一个，一行放不下的截掉。它不是部位：没有键，`Tab` 不经过，数字键的部位编号不变。侧栏不画。插件出错：这一行空着，错误写在视图的提示里。
- 给 agent 读：视图有 `stats` 时，列表前面写一行 `stats: 标签: 值 · …`（`item` 为空）；`follows: "row"` 且给了 `item` 时，写那一行的。插件给不出数字时写 `stats: not given: 原因`，列表照给。
- 旧版不认识 `stats`，按 15.1 的规则把视图按 `kind` 画。插件照旧写 `kind`。
- `ut plugin check` 列出组件时写出 `stats` 和它跟着什么。

### 19.3 `diff` 格式

- `Message.format` 加 `"diff"`：`text` 是统一格式的 diff（`git diff`、`diff -u` 的输出）。宿主把它画成语言为 `diff` 的代码块。Markdown、HTML 里语言写 `diff` 或 `patch` 的代码块也这样画。
- 画法：`+` 开头的行绿色，`-` 开头的行红色（`+++`、`---` 文件头除外），`@@` 行蓝色，文件头（第一个 `@@` 之前和两段之间的 `diff `、`index `、`--- `、`+++ `、`new file`、`deleted file`、`similarity `、`rename ` 行）加粗。`@@` 说了几行，就把后面几行当作这一段的内容（所以段里以 `---` 开头的行是删掉的行）。左边一栏写旧行号和新行号（从 `@@ -a,b +c,d @@` 算）。diff 的行不折行，块可以左右滚动。
- 上限同 18.2：超过 1 MB 的部分不画，末尾写那句话。
- 复制、VISUAL 选中、给 agent 的都是 diff 原文。
- 旧版不认识 `diff`，按 18.1 的规则当纯文本显示，仍然能读。
- 这一版不做：行内改动的字标出、左右对照。

### 19.4 键

- 树形表格的行上，UnifyTerm 先占 `o`（折起或展开）、`O`（全部）、`t`（树或平铺）。只在写了 `"tree": true` 或 `"flat"` 的视图里占（`keys::taken_at_of`），别的表格不变。ut-plugins 现有表格的动作键（`x X c m l e r u R`）不冲突。

### 19.5 ut-plugins 要做的（0.25 发出后）

- procs：进程表写 `"tree": "flat"`（打开时最忙的在最前），行写 `parent`；视图加 `stats`（整机 CPU、内存、进程数）。
- docker：容器表写 `"tree": true`，Compose 项目作为父行；视图加 `stats`（运行、停止、总 CPU）。
- github：PR 的会话里，把改动作为一条 `format: "diff"` 的消息发（要不要读、读多少由 github 定）。
- 都看 `host.version`：0.25.0 及以后才发 `stats` 组件和 `diff`；`tree`、`parent` 旧版会忽略，可以一直发。

## 二十、阈值规则、单元格小折线、日志量柱、状态时间线（0.26，用户 2026-12-04 定）

起因：用户问还能支持什么组件，提出参考 Grafana 的样式。演示页（状态时间线、阈值、单元格小图、日志量柱、图表阈值带）给用户看过，用户定"按推荐来，不过 1-6 都做"。只借面板的画法：Grafana 用 AGPLv3，不看、不抄它的代码，不用它的名字、标志、图标和配色。颜色照旧只用主题色名（第五节）。协议版本仍是 1。

### 20.1 阈值规则 `rules`

- 清单加 `rules`：名字到规则。一条规则：

```json
"rules": {
  "cpu":    {"base": "green", "steps": [{"from": 0.6, "color": "yellow"}, {"from": 0.85, "color": "red"}]},
  "memory": {"steps": [{"from": 4294967296, "color": "yellow"}, {"from": 8589934592, "color": "red"}]},
  "ci":     {"states": [{"state": "queued", "color": "faint"}, {"state": "success", "color": "green"},
             {"state": "running", "color": "blue"}, {"state": "failure", "color": "red"}]}
}
```

- `steps`：值不小于某一级的 `from`，就用这一级的颜色（取最高的一级）；低于第一级用 `base`，没写 `base` 用平常的字色。`from` 按值比较，值的单位同引用它的地方（`share` 是 0 到 1，`bytes` 是字节）。`steps` 没按 `from` 从小到大写的，宿主排好，并在"不收的"里说。
- `states`：状态词和它的颜色，按从轻到重的顺序写（后写的更要紧），给状态时间线（20.5）用。写成列表，不写成对象：JSON 对象的键没有顺序。同一个词写两次：用第一次的，并说明。
- 颜色：主题色名，或 `faint`（浅色）。不认识的词：没有颜色（平常的字色）。
- 引用：表格的列、图表的 y 轴写 `"rule": "名字"`；`stats/get` 的每一项写 `rule`；状态时间线组件写 `states`。清单里引用了没有的规则：去掉引用，并说明。`stats/get` 回答里引用了没有的规则、或值读不成数：当作没写 `rule`（写了 `tone` 用 `tone`，同旧版）。
- 和已有的颜色：`stats` 的项写了 `tone` 又写了 `rule`，用 `rule`。`tag` 列照旧自己带颜色（不做值映射：状态词到颜色由插件给）。行的 `tone` 照旧管第一列。
- 旧版不认识 `rules` 和 `rule`，跳过，数字照旧显示，只是没有颜色。

### 20.2 表格：按规则着色，`trend` 列

- `number`、`share`、`bytes` 列写了 `rule`：数字按规则的颜色画；`share` 的小条也用这个颜色（没有规则时照旧）。别的列写了 `rule`：不管。
- 新的列种类 `trend`：值是一串数（最多 120 个，多的取最后 120 个），画成格子里的小折线，从格子里最小的数画到最大的数。按最后一个数排序。列写了 `rule` 时，线的颜色按最后一个数取；没写时用平常的字色。读不懂的（不是一串数、少于 2 个）画成空。复制和给 agent 读：写最后一个数。
- 旧版不认识 `trend`，当作 `text`，值读不懂，显示成空。

### 20.3 数字条：按规则着色，趋势

- `stats/get` 的每一项加 `rule`（同 20.1）和 `trend: true`。
- `trend`：宿主记下每次读到的这个数（按标签记，只记 `number`、`share`、`bytes`、`time` 能读成数的），最多 30 个，在数字后面画一条 56×14 像素的小折线，颜色同数字。换视图、换筛选、`follows: "row"` 时光标换到另一行：清掉重记。插件不用给历史。
- 旧版跳过这两个字段。

### 20.4 日志量柱

- 日志组件写 `{"type": "log", "volume": true}`：日志上面画一排柱，每根是一段时间里的行数，按级别分三层：错误（红）、警告（黄）、其余（浅色）。宿主用已收到的行（`log/lines` 的 `time` 和 `level`）自己数，协议不变。不写 `volume`：不画。
- 一段多长：从 1 秒、5 秒、10 秒、30 秒、1 分、5 分、15 分、1 时、6 时、1 天里选最短的、让收到的行的时间跨度放进 60 根柱的那个。没有时间（`time` 是 0）的行不数。高 48 像素。
- `H`/`L`：选上一根、下一根柱（第一次按选最后一根），日志停在那一段的第一行（暂停跟随）。`G` 照旧回到最新、继续跟随，并取消选中。选中的柱底色加深，标题行写这一段的时间、行数、错误数、警告数。
- 按级别筛、搜索时：柱照旧数全部收到的行（看的是"什么时候出事"，不随筛选变）。
- 旧版跳过 `volume`，日志照旧。

### 20.5 状态时间线 `timeline`

- 新组件 `{"type": "timeline", "states": "ci"}`，单独一个（前面可以有 `stats`）：`[timeline]`、`[stats, timeline]`。视图的 `kind` 照旧写给旧版（写 `table` 并给列，旧版画成表格）。`states` 引用一条规则的 `states`，没写或没有这条规则：状态都用浅色。
- 请求：

| 请求 | 参数 | 回答 |
|---|---|---|
| `spans/list` | `{view, filter?, item?}` | `{rows: [{id, parent?, label, segments: [{start, end?, state}]}]}` |

- `start`、`end`：毫秒时间戳。没有 `end`：还没结束，画到"现在"，宿主每秒重画让它变长。`state`：一个词，颜色查 `states`。一行可以有多段（容器的运行、重启、停止），也可以一段（CI 的一步）。最多 2000 行，每行最多 500 段，多的不画。`start` 早于 1970 年或晚于 9999 年底的段不画；`end` 晚于 9999 年底的，画到 9999 年底。`end` 等于 `start` 的段（瞬间失败的一步）算 1 毫秒：画成最窄的一条，父行的摘要和时间光标的读数里也有它。
- 行有 `parent`：同 19.1 的树（根、断环、`o`/`O` 折起）。父行可以不给段：宿主按子行算，每一刻取子行里最要紧的状态，最要紧的是 `states` 里写得最靠后的；不在 `states` 里的词最轻。父行自己给了段：用它给的。
- 时间轴：从所有段最早的 `start` 到最晚的 `end`（有没结束的段时到现在）。刻度按时间（同图表的时间刻度）。
- 键：`j`/`k`/`g`/`G` 移行，`o`/`O` 折起，`h`/`l` 移动时间光标（一步是时间轴的 1/60），`H`/`L` 一步 10 倍，`Esc` 收起时间光标。下面一行写：有时间光标时，那一刻每一行的状态；没有时，光标所在行最后一段的状态、这一段的开始和用时；一行有多段时，再写第一段的开始和总用时（不把整行的时长当作这一个状态的）。
- 什么时候读：打开、`view/changed`、换筛选、`refresh`（同表格）。搜索不重读（`spans/list` 没有 `query`）：宿主在已读的行里按 `label` 筛，祖先行一起显示（同 19.1）。
- 动作：`on: "item"` 的动作在时间线的行上按（`item` 是行的 `id`），同表格。
- 时间线只在整个视图里画，不放侧栏：写了 `place: "side"` 时，检查清单把它改回主视图，并在"left out"里说明（同 sources 视图）。
- 给 agent 读（`agents: "read"`）：每行写 `label`、父行、每段 `state 开始–结束`（时间写成 UTC），没结束的写 `state since 开始`。
- 旧版不认识 `timeline`，按 `kind` 画。
- `ut plugin check` 写出 `timeline` 和它用哪条规则。

### 20.6 图表阈值带

- 图表的 `y` 写 `"rule": "名字"`：每一级 `from` 画一条横线（那一级的颜色），从这一级到下一级（或到顶）画很淡的底色；不低于第一级的点（同 20.1，值等于 `from` 算这一级）用它那一级的颜色画小圆点。`base` 不画底色。
- 旧版跳过，图照旧。

### 20.7 键

- 状态时间线的行上，UnifyTerm 先占 `j k g G o O h l H L`（`keys::taken_at`）。日志写了 `volume` 时，日志行上多占 `H L`（`keys::taken_at_of`）。ut-plugins 现有动作键（`x X c m l e r u R`）里 `l` 在 docker 是"看日志"：只在 docker 自己的时间线视图里冲突，做时间线时换一个键。

### 20.8 ut-plugins 要做的（0.26 发出后）

- procs、docker：清单写 `rules`（CPU、内存），CPU、内存列写 `rule`，加一列 `trend`（最近 60 秒的 CPU）；数字条的 CPU、内存写 `rule` 和 `trend: true`；CPU 图写 `y.rule`。
- docker：日志写 `volume: true`；可以加一个"容器最近一小时"的状态时间线（要插件自己记状态变化）。
- github：可以加 Actions 视图，用状态时间线画 job 和 step。
- 都看 `host.version`：0.26.0 及以后才发 `timeline` 组件和 `trend` 列；`rules`、`rule`、`volume`、`trend: true` 旧版会忽略，可以一直发。
