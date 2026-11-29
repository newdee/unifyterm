# 验收记录

## 2026-11-29 · 插件第一期·三（C）：插件在窗口里（未发版）

用户看了 HTML 演示（`keepane share` 分享）后说"按推荐来吧"，三点都按推荐：

1. 界面照邮件的 ✉ 按钮和新邮件提示做。
2. `on_new` 示例改为 `"Feishu {title}: {body}"`，邮件那套名字按位置也认。设计稿和 README 原来写的 `"Feishu {from}: {title}"` 会显示成 "Feishu Lin: Lin"。
3. 多窗口时，别的窗口里图标变灰，并说明插件在另一个窗口里跑。

做了什么：

- **process**：
  - `Lock`：按名字取机器级的锁，邮件同步的锁改为基于它。
  - `hand_off`：启动程序、写入 stdin、一分钟后连同子进程一起结束，从邮件钩子里抽出来。
  - `fill`：一趟扫完的占位符填充。
- **plugin**：
  - `hook::words`/`input`：插件的占位符 `{title}` `{body}` `{view}` `{item}` `{plugin}`，外加邮件那套名字。
  - `folder()`、`InitializeParams::from_host`：`ut plugin` 和窗口共用。
  - `Stop::wait` 改为公开；`lib.rs` 的模块注释改为符合现状。
- **窗口**（`crates/unifyterm/src/plugins.rs`）：
  - 随窗口启动的插件各开一个线程，先拿机器锁 `plugin-NAME`，再跑运行时。
  - 定时器每 250 ms 取一次事件：按钮状态（启动中 / 在跑 / 挂了 / 在别处 / 随视图启动）、各视图未读数之和、`notify` 交给提示并运行 `on_new`、日志行写进 UnifyTerm 的日志。
  - 设置变化时只重启改了的插件（`update`）。`Drop`/`stop` 等插件收尾。
- **`main.rs`**：
  - 标签栏 ✉ 右边画插件按钮：插件的标记用它声明的颜色，带未读数；不在跑时变灰，挂了加红点；悬停提示用 GPUI 的 tooltip。
  - 右下角的提示改成邮件和插件共用一个位置（`Note`），新的替换旧的。
  - 插件的键绑定到带数据的动作 `ShowPlugin`（`#[action(no_json)]`）。视图做出来之前，按键或点按钮显示插件的状态。
- **文档**：设计稿和 README 的 `on_new` 示例和占位符；README 的插件一节写明窗口现在做什么（原来写的是"窗口还不启动插件"）。

写的过程中发现、并在验收开始前修掉的：

- **邮件钩子**：原来用 5 次 `.replace` 依次替换，主题里如果本来就写着 `{account}`，会被换成邮箱名。属于共性问题，收敛到 `fill`，加了测试。
- **`fill` 自己**：遇到 `{` 却找不到 `}` 时，前面的文字会写两遍。补了 `x{a}y{open` 一例。
- **按键弹出的提示**：`ctrl-alt-f` 出现了两次（正文和下面的键行各一次）。改成 `status()` 不带键，悬停提示另加，用 `tip()`。

上机（Windows，临时设置和临时数据目录）：

- 标签栏：`D`（协议不符）灰色带红点，`F` 青色带数字，`G`（随视图启动）灰色。
- 右下角提示：`F Lin` / 正文 / `ctrl-alt-f`。
- `on_new` 跑了 3 次，临时文件里有 3 行。
- 悬停 `D`，提示写出原因和"27 s 后重启"。
- 按 `ctrl-alt-f`，弹出 `running · 0 unread`，键只出现一次。
- 窗口关闭 3 秒后，`fake_plugin` 残留 0 个。
- 锁文件建在临时数据目录里。
- 截图坐标：截图顶部有约 30 px 的黑边，窗口内容的 y 要减去这一段。第一次悬停没出现提示，就是我给的坐标错了。

验收：

1. **静态 + 测试**（计数，干净 1）：
   - workspace clippy 0，fmt 0。
   - process、plugin 按 Linux、macOS 目标跑 clippy，都是 0。
   - process/mail/plugin/ut/unifyterm/assist 的测试 407 通过 0 失败。
   - 许可证清单最新；隐私 0；没有遗留进程。
   - review 记下两点限制：悬停提示里的倒计时只在按钮状态变化时刷新；设置变化时停旧插件，最多会卡住界面几秒。
2. **机制通路**（计数，干净 2）：
   - 补了 3 个测试，都是覆盖缺口，被测代码没有改：`on_new` 真的跑并填好占位符；机器锁让两个窗口里只有一个在跑；`stop` 返回时插件已经结束、锁已放开。
   - 最后一条：用程序不存在的情况测不出来（线程几微秒就放开了锁），改用最小的真插件 `tiny.cmd`/`tiny.sh`（打完招呼就一直不退出）。
   - 4 个变异最终全部被抓到：不拿锁、不跑 `on_new`、未读数不相加、停下时不等待（连跑 3 次 3 次都被抓到）。
   - 锁测试起初假定第一个窗口先拿到锁，但谁先拿到是线程之间的竞争，改成"恰好一个在跑"。
3. **实机 + 边界**（有发现，不计数）。窗口开着时改设置：删掉 `dead`，把 `gh` 改成随窗口启动并加键 `ctrl-alt-g`。按钮跟着变，`ctrl-alt-g` 生效，关窗后没有残留。发现两处：
   - 设置有任何变化，**所有**插件都重启：`fake` 的设置没动，也被重启了，未读数清零。改为按插件逐个比较（`update`）：新增和改了的启动，删掉和改了的停下，没变的照常跑、状态保留。新测试覆盖 a 不动、b 改了、c 新增、再删掉 a 和 c。
   - 窗口等插件收尾的上限 `END_MOST`（2.5 s）和客户端的 `END_WAIT`（2 s）各写各的数字。插件不响应 `shutdown` 时要等 2 s 再 `taskkill`，测试并行、机器忙的时候总时间超过 2.5 s，窗口先返回了，锁还没放开，重启的插件被当成"在别处跑"，30 秒后才重试。改为 `END_MOST = END_WAIT + 2 s`。插件测试连跑 3 次都是 7/7。
4. 可复现 + 静态 + 隐私（计数，连续干净 1）：受影响范围测试连跑 2 次，都是 411 通过 0 失败；workspace clippy 0，fmt 0；process、plugin 按 Linux、macOS 目标跑 clippy 都是 0；许可证清单最新；docs/site/scripts 检查 0 失败；隐私 0；没有遗留进程。
5. 实机（计数，连续干净 2）：窗口开着时新增 `gh`。截图里 `fake` 的未读数在约 5 s 时是 5，约 10.5 s 时是 9，一直在涨；如果在第 5 s 被重启过，那时应该只有 3 左右。这是按假插件每 1.5 s 加 1 的节奏推断的。关窗口后没有残留。
6. 逻辑 + 变异（计数，连续干净 3）：4 个变异都被抓到——每次都重启全部插件、删掉的插件不停、改了的插件不重启、`stop_these` 停错了插件。

   中途出过一次检查事故，不是代码问题：上一次跑变异的调用被打断，变异 2 已经写进文件，恢复还没执行。我当时的"原样"检查只查了变异 1 和 4 的字样，没发现。再跑时锚点对不上，才看出第 186 行还是变异 2 的内容。依据：残留的内容和变异 2 一字不差；恢复后测试 7/7；第 4、5 轮都在那次调用之前跑完。`plugins.rs` 还没进 git，不能用 git 恢复，所以以后跑变异：先备份到 scratchpad，每个变异跑完都从备份恢复，最后核对哈希（这一轮哈希一致）。

遗留：

- 插件卡在打招呼上（最多 10 秒）时关闭窗口，窗口最多等 `END_MOST` 就退出，那个插件进程可能留下来。根治要靠操作系统在父进程退出时连带结束子进程（Windows 用 Job 对象，Linux 用 `PR_SET_PDEATHSIG`，macOS 没有现成的对应办法），这一步不做。
- 插件的视图在第四步。

## 2026-11-29 · 插件第一期·三（B）：插件运行时（未发版）

`crates/plugin/src/runtime.rs`：让插件一直跑着，供窗口使用。启动、打招呼、转发它说的事，结束后按退避重启，直到窗口叫停。`Spec`（程序、打招呼参数、`Restart`）；`Event`：`Up`（清单和被拒的部分）、`Notice`（未读数、通知等）、`Log`（stderr 行、读不懂的行、`host/log`）、`Down`（原因，多久后重启；`None` 表示被停下）。`Backoff`：30 秒起每次翻倍，最多 10 分钟，和邮件同步相同；插件从打完招呼起跑满一个起始间隔，就回到起始间隔。`Stop`：可以打断的等待，叫停时不必等退避走完。窗口调用插件（列表、会话、动作）在第四步。

写的过程中发现一处代码问题（这一步验收开始之前就修了）：退避的"跑了多久"原来从启动进程之前开始算，把启动和打招呼的时间也算进去了。测试并行时，Windows 上起进程要几百毫秒，崩溃的插件也被当成"跑得好"，退避被清零。正式情况下也一样：一个插件卡在打招呼上 10 秒，再跑 20 秒就崩溃，会被算作跑满 30 秒。改为从 `Up` 开始算。另有一处测试参数的问题：起始间隔设成 150 ms，比运行时内部一次等待（200 ms）还短，改为 500 ms。

验收（第 2 轮有发现，之后连续三轮干净）：

1. 机制通路（计数）：4 个变异都被抓到——不翻倍、任何一次运行都清零退避、叫停打断不了等待、`host/log` 被当成通知转出。其中 `host/log` 原来没有测试，给假插件的 `--stderr` 加了一条 `host/log`，测试断言它变成日志、不是通知。文件已还原。
2. 静态一致性（有发现，不计数）：`Spec.name` 没有任何地方读，是死字段，删掉（插件叫什么由窗口知道）；模块注释写"窗口显示它们"，可窗口还没接上，改为"交给窗口去显示"。
3. 可复现 + 静态（计数，干净 1）：插件 crate 测试连跑 5 次，都是 27 通过 0 失败；workspace clippy 0，fmt 0；ut 测试 128/4/4/3 全过；许可证清单最新；docs/scripts 检查 0 失败；隐私 0；没有遗留进程。
4. 边界（计数，干净 2）：程序为空时说明 "no program" 并按退避重试；启动前就被叫停时立即返回，不启动、不报告（新测试，0.1 s 内返回）。
5. 代码正确性（计数，干净 3）：每次启动的 3 个线程在插件崩溃、被停下、或孙进程占着管道（`Drop` 结束整棵进程树）时都会退出；锁中毒有处理；条件变量用 `wait_timeout_while`，不受虚假唤醒影响。遗留：第三步不调用插件，发现不了"插件还在、但已经不回应"，第四步调用超时就重启它。

## 2026-11-29 · 插件第一期·三（A）：从窗口启动程序，收敛到一处（未发版）

用户："go on"（第三步）。做插件运行时之前，先查了"插件程序怎么启动"。窗口直接启动、由用户在设置里写的程序有 5 类，各写各的：

| 程序 | 按登录 shell 的 PATH 找 | Windows 不弹控制台 | 超时连同子进程一起结束 |
|---|---|---|---|
| assist（AI 命令行） | 有（程序 + PATH） | 有 | 有 |
| agents（keepane） | 只找程序，不带 PATH（`command -v`） | 有 | 只结束它本身 |
| `mail.on_new` | 没有 | 没有 | 只结束它本身 |
| `mail.password_command` | 没有 | 没有 | —（等它结束） |
| 插件 | 没有 | 有 | 只结束它本身 |

定性：结构缺陷。"像用户那样启动程序、连同子进程一起结束"这一组功能散在 3 个 crate 里，各写一份：不弹窗口的写法有 3 份，找程序 2 份，结束整棵进程树只有 assist 有。从 Dock 或桌面启动时，`on_new` 和 `password_command` 在 macOS 上找不到 Homebrew 装的程序（`keepane`、`pass`、`op`），在 Windows 上会闪一下控制台窗口。这一点是推断：失败条件和 0.1.1 修过的 agents 问题相同，没有实测。插件被结束后，它启动的子进程（如 lark-cli）会留下来。

修法：新建 `crates/process`（`unifyterm-process`，只用 std），放 `place`（找程序；当前 PATH → 登录 shell 的 PATH → Windows 上当前程序所在目录；写成路径时，Windows 上按 `PATHEXT` 补扩展名）、`Place::command`（用登录 shell 的 PATH 运行）、`login_path`/`login_path_of`、`no_window`、`apart`、`stop`。函数从 assist 搬来，行为不变。5 类都改用它；各调用方原来的行为保持不变，只有两处有意修复：邮件的两个程序和插件按登录 shell 的 PATH 找、不弹窗口；`on_new` 超时和插件被结束时，连同子进程一起结束。插件已经自己退出时不再调 `stop`：unix 上进程被回收后 pid 可能分给别人。agents 原来"先按原样启动、找不到再问 shell"，现在由 `place` 一次找完；Windows 上原来 `Command::new` 会去当前程序目录找，`place` 最后也查这里，没有丢掉原来能找到的情况。README"已知限制"里关于 agents 找 keepane 的一句不再符合事实（写的是 `command -v`），改为说明所有由窗口启动的程序都这样找；网站上没有这句。许可证清单加了 `unifyterm-process`。

验收（连续三轮干净）：

1. 静态 + 测试（计数，干净 1）：workspace clippy 0，fmt 0；process/assist/unifyterm/mail/plugin/ut 的测试 391 通过 0 失败；`notices.ps1 -Check` 通过；docs/site/scripts 检查 0 失败；隐私 0。改过的文件都是 LF，和 index 一致（assist 那份工作区原来是 CRLF）。改动净减 208 行。review 没发现问题：agents 超时只结束程序本身，和原来一样；登录 shell 只问一次，过滤规则不变。写测试时发现两处测试问题，都不是代码问题：一是"结束整棵树"的测试起初抓不到变异，因为 Rust 给 `cmd /c` 加的引号 cmd 不认，孙进程根本没跑起来，改用 `raw_arg`，并加一个不结束的对照（它必须写出标记），之后变异被抓到；二是 Windows 不分大小写，找到的是 `tool.EXE`，比较时改成不分大小写。
2. 机制通路（计数，干净 2）：补了"当前程序目录"的测试（测试程序找它自己），属于测试覆盖缺口。4 个变异都被抓到：不查当前程序目录、不补 `PATHEXT`、登录 shell 的 PATH 不设到命令上、`password_command` 找不到时不说明。文件已还原。
推送后 CI 发现（Linux、macOS 的 lint 失败，Windows 通过）：测试辅助函数 `a_tree` 用 `cfg!(windows)` 分两支，Windows 那一支在 unix 上也会编译，里面的 `inner` 只在 `#[cfg(windows)]` 块里用到，于是报"变量没用到"和"不必是 mut"。本机只跑 Windows 的 clippy，只在 unix 上编译的代码检查不到。改成 `#[cfg(windows)]`/`#[cfg(not(windows))]` 两个函数。本地装上 `x86_64-unknown-linux-gnu`、`aarch64-apple-darwin` 两个目标：没有 C 依赖的 crate（process、plugin）按这两个目标跑 clippy，都是 0；有 C 依赖的交给 CI。

3. 边界 + 实机（计数，干净 3）。用真 `ut.exe`（Windows）：只写名字靠 PATH 找到；`.cmd` 包装靠 `PATHEXT` 找到；路径不带 `.exe` 也能找到；`.cmd` 包着的不回应插件 2.48 s 结束，底下的 `fake_plugin.exe` 残留 0 个；不在 PATH 里的名字，报错说明找过哪些地方。unix 一侧（登录 shell 的 PATH，用一个自制的"登录 shell"测）在 CI 的 macOS 和 Linux 上跑。

## 2026-11-29 · 插件第一期·二（后半）：设置里的插件、插件客户端、假插件、`ut plugin`（未发版）

用户："开始吧"、"可以不发版本，不过代码可以推上去吧"。按 `docs/plan-plugins.md` 第一期第二步。

- 设置：`[plugins.NAME]`（`command`、`background`、`keys`、`on_new`、`settings`），结构体 `Plugin`，`Config.plugins` 按名字。名字用协议的规则（`manifest::is_name`，不以 `-` 开头；config 因此依赖协议 crate）。插件的键算"自己写的键"：默认键让给它（`give_way` 收插件的键），和 `[keys]` 里写的或别的插件的键冲突就拒。`settings` 原样交给插件，转 JSON 用 `Plugin::settings_json()`。
- 改设置：`File::set_plugin`（只换 `command`，原有的键和设置留着；被拒不改文件）、`remove_plugin`（最后一个删掉后 `[plugins]` 也删）。
- 客户端（`crates/plugin/src/client.rs`）：起进程（不经 shell；Windows 不开控制台窗口），打招呼限时 10 秒，按 id 对应回答，不是回答的通知、标准错误、读不懂的行都留着待取，插件来的请求一律回"未提供"。超过 8 MiB 的行不读、剩下部分丢掉。插件结束或超时都是错误，不会卡住。打招呼失败直接结束进程；打了招呼但不用（协议不符、清单整个不合规）先发 `shutdown`；`Drop` 保证不留进程。
- 假插件（`crates/plugin/examples/fake_plugin.rs`）：一个 inbox 视图三个会话，回复要先问；可以让它出各种错（`--protocol N`、`--garbage`、`--slow MS`、`--crash-after N`、`--notify-every MS`、`--stderr`、`--sloppy`、`--long`）。
- `ut plugin`：`list`、`check NAME`、`check -- PROGRAM…`（不在设置里的，用插件自报的名字，数据放临时目录并删除）、`add NAME -- PROGRAM…`（先检查，打了招呼才写进设置；重加时把已有设置交给它）、`remove NAME`。进命令树和用法，`ut.json` 重新生成。README 加"Plugins"一节、设置表一行、命令表四行。窗口还不启动插件（第三步）。

验收（每轮换视角；发现代码问题的轮不计数）：

1. 机制通路（计数，干净 1）：4 个变异——插件键和 `[keys]` 冲突不查、默认键不让给插件键、超长行剩下部分不丢、不用的插件不发 `shutdown`——都被抓到，文件还原。中途两处失败都是测试自己的期望：第 3 个变异起初漏网，因为测试只查"有 not read"，没查条数；收紧后把条数写成 1，而假插件每次回答前都写一行（hello 和列表共 2 行），改成 2。被测代码没有改动。workspace clippy 0；config/plugin/ut/programs 测试 243 通过 0 失败；docs/scripts 检查 0 失败；隐私 0。
2. 逻辑与不变量（有发现，不计数）：
   - TOML 日期经 `serde_json::to_value` 变成 `{"$__toml_private_datetime": …}`，插件拿不到字符串。共性：窗口第三步也要转换。收敛到 `Plugin::settings_json()`，日期写成 TOML 的文本。把这一支换回 serde 直转，测试就失败，以此证实问题存在。
   - 起进程后、创建读线程失败时，`Child` 没交给 `Client` 就被丢弃，进程留着。边界遗漏，拆出 `readers`/`greet`，失败时先杀进程。
3. 边界与退化输入（有发现，不计数）。用真 `ut.exe`、临时设置和临时数据目录跑了 17 种输入：没有设置文件、空 `[plugins]`、32/33 个字符的名字、程序不存在、立刻退出、只输出乱码就退出、中文和日期设置等。结果没有遗留进程，也没有遗留临时目录。
   - `ut plugin add -x` 被接受。插件清单的名字规则不许 `-` 开头，设置却许：同一个规则两份。插件名改用协议那一份。邮箱名不动，改了会让已有设置里这类名字整份失效。
   - `plugins = {}`（内联表）时 `add` 报 "not a table"。同类 5 处：`set_mailbox` 的 `mail`、`mail.accounts` 两处，`set_plugin` 三处。收敛到 `table_in`：遇到内联表，转成标准表，内容保留。测试覆盖插件和邮箱两种。
4. 代码正确性 + 文档一致（有发现，不计数）：
   - 写请求在调用线程里同步写 stdin。插件不读时管道写满，调用永不返回，10 秒超时管不到写这一步。结构缺陷，改为专门的写线程：调用方放进通道立即返回，结束时丢掉发送端，插件读到 EOF。假插件加 `--deaf`（打完招呼就不再读）；新测试用 4 MiB 正文，300 ms 超时返回。"老写法会卡住"是按管道缓冲推断的，没有实际跑老写法。
   - 设计稿第 201 行写的是"用户确认后才写进设置"，`add` 却检查通过就写。改为打印描述后问 `[y/N]`，只认 y/Y/yes，读不到回答就不写，`--yes` 不问。命令树、用法、README 同步。测试覆盖 n、空、"yes please"、y、`--yes` 五种。
   - `HELLO_WAIT` 的注释说的是两个常量，rustdoc 只挂在第一个上：分开写。
5. 可复现（计数，干净 1）：客户端测试连跑 5 次，结果相同（8/0，用时 1.77–1.93 s），没有遗留进程。`ut --opencli` 单独编译、工作区编译和 `ut.json` 三者哈希相同（`EAE0396899A0096A`）。config/plugin/ut/programs/unifyterm 的测试连跑 2 次，都是 415 通过 0 失败（`set_mailbox` 改了，窗口的添加邮箱表单也调用它，所以带上 unifyterm）。workspace clippy 0，fmt 0，docs/site/scripts 检查 0 失败。
6. 机制通路·后加的代码（计数，干净 2）：5 个变异，4 个被抓到：`--yes` 不起作用、任何回答都算同意、内联表不转换、插件名许 `-` 开头。第 5 个（结束时不关插件的 stdin）漏网。这个变异只会让结束多等 2 秒，结果不会错。漏网的原因是假插件收到 `shutdown` 就自己退出，测不到等 EOF 的插件，属于测试覆盖缺口，不是代码问题。补了假插件 `--till-eof` 模式和测试（结束用时须小于 1.5 s）：原代码通过，变异失败。文件已还原。
7. 静态一致性（有发现，不计数）：没有未使用的常量；`is_table_name` 已无残留。`background`、`on_new` 现在只被列出和校验，与 README"窗口还不启动插件"一致。发现两处注释与代码不符：假插件的用法行漏了 3 个选项，改成 `[OPTION...]`，选项只列一次；客户端注释说窗口在用它，改成"第三步窗口将……"。
8. 边界 + 实机（有发现，不计数）。用真 `ut.exe` 往 stdin 管道送回答：n 和空输入都不写入（退出 1）；Y 写入；`--yes` 不问；内联表能加；`[keys]` 和插件键冲突时整份设置被拒并说明；`--opencli` 里有 `--yes`；没有遗留进程。
   - 发现：不回答的插件（`--deaf`）`check` 用了 4.09 s。`shutdown()` 先等回答最多 2 s，`end()` 再等最多 2 s，和注释、设计稿的"给 2 秒"不符。边界遗漏，改为发出 `shutdown` 不等回答，只在一个 `END_WAIT` 里等进程退出。新测试要求用时在 `END_WAIT` 与 `END_WAIT`+0.8 s 之间；老写法用 4.01 s，测试失败。
9. 代码正确性（有发现，不计数）。重读客户端：回答和 `Ended` 出自同一读线程，顺序有保证；进程被杀后写线程写失败、自己退出；`Drop` 收尾。已知限制，不在这一步改：插件一直不读时，通道里的行会越积越多。现在只有 `ut plugin` 用，量很小；第三步窗口常驻时要处理（例如超时后重启插件）。
   - 发现：`add` 在检查前就建了插件的数据目录（插件打招呼时也可能往里写）。回答 n 或检查失败后，目录留着。边界遗漏：记下目录原来存不存在，没写进设置就删掉原来不存在的目录；原来就有的不动。路径收敛到 `folder()`。测试里的假 `look` 会像插件一样往目录写文件；去掉删除这一步的变异被抓到。中途有一处测试顺序错（循环最后一次回答 y，目录本该留着），改成在每次循环里比较。
10. 可复现 + 静态（计数，干净 1）：config/plugin/ut/programs/unifyterm 测试连跑 2 次，都是 417 通过 0 失败；客户端测试连跑 3 次，都是 10/0，用时 2.04–2.37 s。workspace clippy 0，fmt 0，docs/site/scripts 检查 0 失败；隐私扫描（已跟踪的改动和未跟踪文件）0；没有遗留进程。
11. 边界 + 实机（有发现，不计数）。用真 `ut.exe` 看数据目录：拒绝、协议不符、程序不存在，三种情况都不留目录；原来就有的目录拒绝后照旧（里面 1 个文件还在）；同意后留着；`remove` 之后目录还在。
   - 发现：`ut mail account remove` 先确认（不在终端要 `--yes`），并删掉凭据和本地数据；`ut plugin remove` 不确认，数据目录也留着。插件目录里可能有它的登录令牌，删了插件令牌还留着。按邮箱的做法补齐：`remove NAME [--yes]` 先问，再连目录一起删。只有设置里有的名字才删，这些名字都合规则，所以删不到 `plugins/` 以外。
   - 同类：仓库里 3 处 `[y/N]`（邮件发送、删邮箱、插件 add），什么算同意各写各的（邮箱只认 y，add 认 y/Y/yes）。收敛到 `said_yes`：y 或 yes，不分大小写。邮箱只放宽、不收紧。
   - 不在终端时，管道里的字不算回答：`run` 的输入改为 `Option`，没有输入又没给 `--yes` 就拒绝，并说明加 `--yes`。`add` 在启动插件前就拒绝；去掉这一步的变异被抓到（测试要求此时没有任何输出）。`--yes` 的位置跟邮箱一样放在名字后面（`add NAME [--yes] -- PROGRAM`）。命令树、用法、`ut.json`、README 同步。
   - 测试期望写错过两处（这一轮已不计数，记下以备查）：紧贴 `[plugins.fake]` 的注释被 toml_edit 当成这张表自己的注释，删表时一起删，这是合理的，改成中间隔一张表；上一步回答 y 后目录本就存在，先删掉再测"不留目录"。
12. 逻辑与不变量（有发现，不计数）。"删不到 `plugins/` 以外"：`add` 先校验名字再算目录，`remove` 只删设置里有的名字，`check --` 只删自己建的临时目录。"只问人"：不在终端时传 `None`。"设置不写一半"：先解析校验，再保存。三条都成立。实机：`ut setting` 不列插件表（和 `mail.accounts` 一样）；`setting set/reset` 改别的设置后，插件表原样留着。
   - 发现：`ut plugin add fake x`（少了 `--`）报的是 `ut plugin check -- PROGRAM`，提示错了。`after_dashes` 的提示写死了。改为由调用方传入自己的用法；测试按两种用法分别核对。
13. 可复现 + 静态 + 隐私（计数，连续干净 1）：受影响范围测试连跑 2 次，都是 419 通过 0 失败；客户端测试连跑 3 次，都是 10/0，用时 2.06–2.24 s。`ut --opencli` 单独编译、工作区编译和 `ut.json` 三者哈希相同（`6A8D1C1020634400`）。workspace clippy 0，fmt 0，docs/site/scripts 检查 0 失败；隐私扫描 0；没有遗留进程。
14. 机制通路·后加的代码（计数，连续干净 2）：5 个变异都被抓到——`remove` 不删目录、`remove` 不问、`said_yes` 只认 y、不在终端照样读输入、报错提示不按调用方的用法。文件已还原。
15. 边界 + 实机（计数，连续干净 3）。用真 `ut.exe`：
   - 不在终端时，管道送 y 的 `add` 被拒，不留目录，也不写设置。`--yes` 写入。
   - 管道送 y 的 `remove` 被拒，设置和目录都在。`remove --yes` 两样都删，目录里的 token 文件一起删掉。
   - 再删一次，说明设置里没有这个插件。少了 `--` 或 `--yes` 放到名字前面时，提示给出 `add` 自己的写法。
   - 没有遗留进程。受影响范围测试 419 通过 0 失败。

推送后发现：从 `092b7b0`（协议 crate 加入工作区）起，连续 4 次推送 CI 都失败在 Linux 的"许可证清单"一步：`THIRD-PARTY-NOTICES is out of date`，缺 `unifyterm-plugin 0.9.7` 一行。我当时没发现，原因有两条：一是推送后没看 CI，用户说"不发版、推上去"，我把推上去当成了终点；二是本地每轮跑的是 docs/site/scripts 三个检查，没有 `notices.ps1 -Check`，而依赖一变，这个检查就会失败。修法：用 `target/tools` 里的 cargo-about 0.9.3 重新生成（`about.toml` 已固定目标平台，在哪台机器上生成结果都一样），`-Check` 通过。以后 `Cargo.lock` 有变化时，本地验收加跑这一项；推送后等 CI 出结果再算完。

遗留（不在这一步）：窗口还不启动插件（第三步：后台启动、重启退避、badge、on_new；那时要处理插件一直不读时通道里越积越多的问题，以及从桌面启动时 PATH 不是用户的）；`ut program show` 断管时以 101 结束（原有问题，上一条已记）。

## 2026-11-29 · 插件第一期·二（前半）：ut 的命令补全（未发版）

用户："这一步可不可以顺便把ut 的命令补全也一起做了？我看ut 命令后面没有自动补全"；只做 UnifyTerm 候选框，shell 的 Tab 补全另起一步（用户选推荐）。

定性：结构缺陷。候选框的补全来自程序自己的命令清单（OpenCLI），`ut` 管着这些清单，自己却没有一份；各子命令各写用法、各自解析，没有一棵命令树。手写一份 JSON 会随每个新子命令走样。根治：

- `crates/ut/src/cli.rs`：ut 自己的命令树（数据），`ut --opencli` 按它写出 OpenCLI。不含 114 个 Unix 命令（平时直接用名字调用；各系统不同）。
- 测试双向核对：命令树和 9 个子命令的用法说明（路径和选项，两边都不许多也不许少）、和 ut 的总用法（每个子命令、根选项；`skill`、`mcp` 的选项）；读用法的规则也有测试（跟在用法行下面、中间没有空行的 `[`/`--` 行算同一条）。
- `crates/programs/descriptions/ut.json` 是这棵树写出的文本，测试保证一致（`UT_WRITE_DESCRIPTION=1` 重写；docs-check 把它记为内部变量）。`unifyterm-programs` 编进它（`carried()`），读文件夹前就有、文件夹不存在也有，版本按当前版本补；文件夹里另有一份 ut 的不读并说明；`ut program` 列出它，只有它时提示添加别的；`ut program remove ut` 说明它是自带的（文件夹里真有旧文件则照删）。

中途发现：

- 测试自己的读法把用法说明下面（空行之后）对选项的解释当成了用法（检查的错，改为空行后不再续）。
- 结构：描述最初用 `serde_json::Value` 拼，键的顺序取决于 serde_json 的 `preserve_order` 特性；单独编译 ut 时没开、和 unifyterm 一起编译时（工作区里另有依赖打开它）开了，于是同一份代码写出两种文本，`cargo test -p ut` 过、和 unifyterm 一起测就不过（CI 的 `--workspace` 也会不过）。`cargo tree -e features -i serde_json` 证实。改为用结构体写出（字段顺序固定），两种编译下逐字节相同。同类检查：仓库里没有别的"生成 JSON 文本与存档逐字比较"；插件协议的消息同样用 `json!`，只做解码后比较，不受影响（上一条记录里"键按字母序"只在单独编译时成立）。
- `ut program remove ut` 说"没有 ut 的描述"，和列表矛盾：改为说明它是自带的。
- 另：`ut program show` 在输出管道被提前关掉时以 101 结束（原有问题，`ut --list` 处理了这种情况，它没有）；记下，未改。

实机（临时设置、临时数据）：`ut ma` 候选 `ut mail`（"the mailboxes, as text"），`ut mail acc` 候选 `ut mail account`，`ut view --mode ` 列出 kitty、iterm、sixel、half、braille、ascii。

验收（前几次有发现，之后连续三轮干净）：

1. 可复现：单独编译和与 unifyterm 一起编译的 `ut --opencli` 与存档三者哈希相同（`5EF87C72A45E132F`）；ut 的测试连跑 3 次结果一致（134 项全过；中途把测试名里的 "failed" 当成失败是检查脚本 `-match` 不分大小写的错，改用 `-cmatch`）。
2. 变异：3 个都被抓到（`remove ut` 只说没有、必需参数写成可选、列表的提示永不出现），文件还原。之前一轮另有 5 个（少一个选项、用法多一条命令、树变了存档没变、文件顶替自带的、读文件夹前没有自带的），也都被抓到。
3. 静态 + 全量 + 边界：fmt、workspace clippy 0；docs/site/scripts 0 失败；隐私 0；`cargo test --workspace` 474 通过 0 失败；`ut program remove ut` 退出 1 并说明是自带的。

## 2026-11-29 · 插件第一期·一（补）：样式字段；排列由 UnifyTerm 决定（未发版）

用户看了 HTML 演示（飞书视图 + 实时协议消息 + `ut plugin check`）后问"显示样式是否也可以通过插件协议配置"、"样式排列呢？比如有哪些窗口"，同意：排列和样式由 UnifyTerm 决定，插件只给语义。演示中发现设计稿没说谁标已读：定为 `thread/get` 即"打开看了"，标不标由插件决定并发 `badge`。

- 类型：清单加 `icon`（1–2 个字符；没给、太长、含控制字符用标题第一个字，后两种说明原因）、`accent`；视图加 `initials`；`Item.tags` 改为 `Tag {text, color}`，纯字符串也可；颜色 `Color` 只认主题的 6 个颜色名，不认识的读成 `Unknown`（画成无色），不让整条失败。
- 设计稿：inbox 四块按声明出现（筛选看 `filters`、写看有无 compose 动作）；一个插件多视图在顶部切换；`side` 侧栏位置放第二期；agents 侧栏以后可做成 keepane 的 `side` 插件。

验收（连续三轮干净）：

1. 变异：3 个都被抓到（太长的图标照用、纯文字标签被加上颜色、不认识的颜色让整条失败），文件还原；测试 11 通过。
2. 边界 + 静态：fmt、workspace clippy 0；探测：5 个字符的组合表情算太长（用标题第一个字并说明）、没有文字的标签被拒、`Red` 不是颜色名（画成无色）；探测已删除、文件还原。
3. 可复现：测试连跑 3 次结果一致（11 项全过）。

## 2026-11-29 · 插件第一期·一：协议的数据类型（未发版）

用户同意 `docs/plan-plugins.md` 的设计和分期后："开始吧"。按"先写数据结构"：新 crate `unifyterm-plugin`，只有协议本身，没有界面和进程管理。

- `types.rs`：第一期用到的消息（initialize、items/list、thread/get、file/get、action/run 的参数和回答；badge、notify、view/changed、status、host/log）。字段 camelCase；对方多给的字段跳过、少给的有默认值（新旧版本互通）。`FileGot::within`：只认插件自己文件夹里存在的文件（`..` 走出去、文件夹本身、不存在的都拒绝）。
- `manifest.rs`：插件的清单和规则。整个不用：协议版本不对、名字不是小写字母数字和 `-`（≤32，它要当设置表名和密码分区）、两个视图同 id。只去掉那一项并说明：不认识的视图类型、会发出东西却不问的动作（`sends` 没有 `confirm`，空白的也算）、重复的动作 id、不是一个键的 key、指向不存在视图的动作、名字不合规或重复的工具。给 agent 的工具只有 `readOnly` 或 `draft` 的。
- `wire.rs`：JSON-RPC 2.0 一行一条；`Call` 把方法名、参数、回答绑成一个类型；`decode` 认出请求、通知、回答，非法的行报错并带前 120 个字符；一行最多 8 MiB；CR LF 结尾也能读。
- 设计稿同步：动作多了 `views` 字段；`host/log` 是通知不是请求。

验收（连续三轮干净）：

1. 变异：5 个都被测试抓到（会发出东西不问也放行、任何协议版本都收、文件夹外的文件也认、不限行长、所有工具都给 agent），文件按字节还原。
2. 边界 + 静态：fmt、workspace clippy 0；临时探测：空行和空白行报错、1000 个三字节字符的长行能读、坏行的摘录在字符边界截断并带"…"、没有视图的清单可用；探测已删除、文件还原。测试 9 通过。
3. 可复现：测试连跑 3 次结果一致（9 项）；同一请求在两次运行里各编码 3 次逐字节相同（键按字母序：`{"id":1,"jsonrpc":"2.0","method":"items/list","params":{"cursor":"c","filter":"Unread","view":"chats"}}`）。

## 2026-11-29 · 0.9.7：macOS 版用 Developer ID 签名

发布：CI 全绿（159d2b5）；标签 `v0.9.7`；release 13m19s（02:34:55–02:48:14），18 个文件后发布。macOS 两个任务的日志："UnifyTerm.app: valid on disk"、"satisfies its Designated Requirement"、"no notarizing account: signed only"；aarch64 任务签名后运行 `UnifyTerm 0.9.7 (159d2b5)`、`ut 0.9.7 (159d2b5, 114 commands)`。在用户的 Mac 上（自己的 pane、临时目录，下载 61594306 字节、哈希 OK）：单独的 `unifyterm`、`ut` 和 `.app` 都是 Developer ID Application 签名、三级 Authority、带时间戳、Runtime Version 26.5.0、`codesign --verify --strict` 通过；designated requirement 是 `identifier "io.github.newdee.unifyterm" and anchor apple generic … and certificate leaf[subject.OU] = <Team ID>`（不再含构建哈希）；单独的程序在 Mac 上直接运行正常（没有 smep 那种 AMFI 杀进程）。两次验证因为下载慢被我提前关了 pane，留下 1 个临时目录，已找出删除。Release 正文写了改动；formula 3/3、Scoop 1/1、仓库清单哈希一致；线上 index 0.9.7，"not notarized" 一句在线。

用户："为啥每次启动时候，mac上都要输入密码，两次，询问unifyterm使用钥匙串"。

定性：结构缺陷（发布方式）。在用户的 Mac 上只读查到：装的 unifyterm 三处都是 `Signature=adhoc`、`TeamIdentifier=not set`，标识 `unifyterm-11f2be2ac56c6886` 带构建哈希；钥匙串里 `unifyterm-mail` 2 项（两个邮箱的授权码）、OAuth 0 项。钥匙串的"始终允许"记的是程序的签名，ad-hoc 签名每次构建都变，所以每次更新后两个邮箱各问一次。用户选了 Apple Developer ID，并指出 magpie 已有证书：本机 `~/.certs` 有 magpie 用的 p12（核对：base64 解码与 p12 一致，密码能打开，指纹与证书说明一致，有效期到 2031-08-30）。签名者会公开显示为公司名，和"公开内容不含公司名"的规则冲突，已问过用户，用户定"用，照 magpie 做"；证书只进 Secrets，仓库文件里不写公司名。

做了什么：4 个 Secret（证书、密码、签名身份、Team ID）从本机文件直接写进 newdee/unifyterm（值不经过对话）；release 的 macOS 任务导入到本次运行的临时钥匙串，单独签 `unifyterm`、`ut`（hardened runtime、时间戳、固定标识 `io.github.newdee.unifyterm` / `io.github.newdee.ut`），签后在同架构的 runner 上运行 `--version`；`make-app.sh` 在设了 `SIGN_IDENTITY` 时先签包里的 `ut` 再签 app。不用 `--deep`：smep 的验收记录里，包里签的程序单独拿出来验签失败、启动即被杀（AMFI）。公证要 Apple ID 和 App 专用密码，用户不记得（本机、smep、magpie 的文档里都没有记，smep 也只签名），暂只签名，流程在缺这两个 Secret 时跳过公证。

验收：静态（scripts-check 0 失败、YAML 解析、`bash -n make-app.sh`、docs/site 检查 0 失败、仓库无公司名）；逻辑审读（单独程序先签先复制，包里那份另签；两份标识相同、团队相同；少证书多身份时签名失败、Release 停在草稿；缺公证账号时只签名）。机制要在真实 release 上看：签名、`--version`、Release 发布，以及在用户的 Mac 上只读核对 `Authority=Developer ID Application`。

## 2026-11-29 · 0.9.6：上方向键一直翻 shell 的历史

发布：CI 三个系统全绿（0faddf0）；标签 `v0.9.6`；release 11m45s（16:43:32–16:55:17，四个任务同时开始，18 个文件后发布）；Release 正文写了改动；formula 3/3、Scoop 1/1、仓库 scoop 清单哈希一致（无 CR）；线上 index 有 0.9.6 三处、无 0.9.5。

用户："终端里按上方向键的时候，第一次可以跳到上个命令，但是再按一次就进入候选框里了"。

定性：结构遗漏。候选框按"输入行上有字"就打开，分不出字是打的，还是 shell 翻历史放上去的；第一次 Up 交给 shell，调出的命令让候选框打开，第二次 Up 就被候选框拿去选行。同一假设只有这一处（候选框的开合都在 `candidates.rs`）。改为：候选框没开时 Up/Down/Ctrl-P/Ctrl-N 交给 shell，并记下"在翻历史"，直到打字、粘贴、按别的键，或输入行消失（命令开始运行）才结束；翻历史期间候选框不开。候选框开着时 Up/Down 照旧在框里选。

中途发现：第一次修完实机仍然复现——PowerShell 换下一条命令前先把输入行清空，空行走的是"全部重置"，把翻历史的标记也清了。改为空行只关候选框，输入行消失才全部重置；单元测试加了"中间一次空行"这一步。粘贴（Ctrl+Shift+V 是动作，不经过按键处理）也结束翻历史。

另：第一次实机检查只给了临时数据目录、没给临时设置，窗口用了用户的真实设置，同步了真实邮箱到临时目录（截图里出现一封真邮件的标题；没有离开本机）。已删除那两个数据目录和截图，之后的检查都用空的临时设置；记入记忆。

实机（临时设置、临时数据，依次运行 echo abc、echo ab、echo a）：修改前，第一次 Up 调出 echo a 并弹出候选框（echo ab、echo abc），第二次 Up 选中候选框里的行；修改后，Up 三次依次是 echo a、echo ab、echo abc，候选框不开；Down 回到 echo ab；退格后打 a，候选框回来；Esc 清空后打 ech，候选框出现。

验收（前三次有发现，之后连续三轮干净）：

1. 实机：第一版修复无效（空行重置）。不计数。
2. 变异 + 全量：2 个变异都被抓到（空行全部重置、翻历史时照样提问）；381 通过 0 失败。（计数后来被下一条重置）
3. 入口审读：粘贴不结束翻历史。不计数。
4. 静态 + 入口（干净）：开始翻历史 1 处，结束 3 处（别的键、打字、粘贴）加输入行消失；fmt、workspace clippy 0；docs/site/scripts 0 失败；隐私 0、CRLF 0。
5. 实机（干净）：最终版本 Up 三次 echo a/ab/abc 无候选框，打 ech 候选框出现。
6. 可复现（干净）：测试连跑 3 次，哈希 `AE-F5-7C-9E-F2-4F`，每次 381 通过 0 失败。

## 2026-11-28 · 0.9.5：升级不再让设置失效；Mac 上添加邮箱的表单不重叠；更新时提示重开

发布：CI 三个系统全绿（88ea0d8）；标签 `v0.9.5`。新的 release 流程第一次运行，逐项核对：草稿在 5 秒内建好；四个系统同时在 07:49:08–09 开始；Windows 日志 "Restored from cache key v0-rust-build-Windows_NT-x64-a276d52a-3a7f7f73 full match: true"，Build 233 秒（前两次冷编 691、896 秒），四个任务都没有再存缓存（Post 0–1 秒，原来 35–58 秒）；发布任务数到 18 个文件才发布，草稿转正；清单提交 1aed34e 到 main（从 Linux 提交，原始字节无 CR）。从标签到结束 11m36s（07:48:58–08:00:34），以前中位数 27m29s（n=9）；现在最慢的是 macOS aarch64（11m09s，无缓存可用，如预期）。`gh` 按标签找草稿 Release 可行（view、upload、edit 都成功）。Release 正文写了改动；formula 3/3、Scoop 1/1、仓库清单哈希一致；线上 index 有 0.9.5 三处、无 0.9.4，raw install.sh 是新的。

用户（Mac，0.9.4）："打开就报错，然后删了toml文件后，原来配置的邮箱又没了。UnifyTerm: settings not used: in …/config.toml: keys.select_all and keys.agents both have "cmd-a": a key does one thing"；"mac全屏下，imap server和servers by hand样式重叠了"；"在已有邮箱的情况下，add a mailbox的样式也是重叠"；"每次更新后，原来的任务栏图标都不能用，变成？"。

定性：

1. 设置失效：共性、结构缺陷。用户以前把 `keys.agents` 设成了 `cmd-a`；0.9.4 给新命令 select_all 的 macOS 默认键也是 `cmd-a`。检查把"程序补上的默认键"和"用户写的键"同等对待，一处冲突就整份文件不用，邮箱也跟着不见。每次给新命令加默认键都可能这样。改为：用户写的键优先，只有默认键的命令让出那个键（保留它别的键），窗口第一个标签、`ut setting set/reset`、设置界面都说出让了什么；两个都是用户写的仍是错误。所有读设置的地方（32 处）都经 `Config::parse`，一处修好。另外"settings not used"改为说明文件原样保留、改好就恢复（用户删文件是因为不知道这一点）。
2. 表单重叠：共性，同 0.9.1、0.9.3 的根（会折行的字没有确定宽度，GPUI 按一行量高）。登录方式的格子用 `flex_grow` 分宽，字宽的 Mac 上说明折行、高度量少，压住下面的 IMAP server。改为按窗口算表单宽度（`Widths::form`，列表在时扣掉列表）和格子宽度（两格放得下就两格），格子里的字给确定宽度；同类的还有浏览器登录码旁边的字、键盘方案新加的遮罩卡片和帮助（都改为确定宽度）。Mac 上的原因是推断：Windows 上旧代码在 770 宽也没有重叠（旧布局把前两格各放一行），复现不出；能证明的是新布局在字折行时高度对（770 宽，标题和说明各折两行，下面不压）。
3. Dock 显示 "?"：运行中的旧 UnifyTerm 的应用被删掉换新（install.sh 是 `rm -rf` 再复制；brew 升级删掉旧版本目录），macOS 找不到它的图标。试过原地更新（`rsync -a -c --delete`）：WSL 上 6 项都对（目录保留、文件换新、多余的删掉、同大小同秒的文件也更新、运行中的不受影响、和新版一致），但在 Mac 上 openrsync 写应用包里的文件被拒（"Operation not permitted"，推断是 macOS 的 App 管理保护），会让更新半途失败，所以撤回。改为 install.sh 发现 UnifyTerm 正在运行时，提示退出再打开（Mac 上 `pgrep -x unifyterm` 能认出正在运行的 UnifyTerm，已核对）。在 Mac 上只用了自己开的 pane、临时目录，做完关掉。

新 bug 风险：用户没写 `[keys]` 时没有任何键让出（测试）；键写成自己的默认键时不算让出（测试）；两个都是用户写的仍然拒绝（测试），edit.rs 里原来"agents 设成 ctrl-tab 被拒"的用例按新规则改为"接受并说出 next_tab 让出"，另加两个都写时拒绝的用例。

验收（前两次有发现，之后连续三轮干净）：

1. 变异 + 全量：3 个变异都被抓到；全量 1 个失败：edit.rs 的旧用例（见上），同时发现 `ut setting` 改键时不说让出了什么，补上 `File::keys_given_way` 并在命令行、设置界面说出。不计数。
2. 变异 + 全量：4 个变异都被抓到（不让出、连用户写的也让出、登录码宽度不扣码、表单宽度不扣列表），文件按字节还原；379 通过 0 失败。计 1。
3. 实机复现（Windows，`agents = ["ctrl-shift-a"]` 加两个邮箱）：窗口打开，顶部一行说 select_all 让出、没有键了；Ctrl+Shift+A 开侧栏；邮件两个邮箱都在。计 2。
4. 静态 + 可复现：workspace clippy 有 1 处（测试里的常量断言，之前只对两个包跑了 clippy）。不计数，改为 `const { assert!(..) }`。
5. 静态（干净）：fmt、workspace clippy 0；docs、site、scripts 检查 0 失败；隐私 0；真写错的文件显示 "settings not used (the file is kept as it is): … both have …"。
6. 不变量（干净）：读设置 32 处都经 `parse`；让出（第 926 行）在检查（第 958 行）之前，都只在 `parse` 里；说出让出的地方 5 处（窗口启动、重读日志、set、reset、设置界面）。
7. 可复现（干净）：4 个 crate 的测试连跑 3 次，结果行哈希都是 `50-AB-F6-B0-DF-4F`，每次 379 通过 0 失败。

同一版（发版前）又修：用户："在邮件列表往下跳的时候，邮件列表不会滚动……用鼠标可以滚动，但是按键jk不行"、"邮件内容区也是这个问题"。

- 定性：共性、结构遗漏。键盘光标在三处可滚动的列表里移动（会话列表、会话、附件列表），都没让列表跟着滚。改为光标一动就 `scroll_to_item`（列表在 `choose` 里，所以 j/k、g/G、Ctrl+d、回车、筛选都跟着）；会话里 Ctrl+d/u 改为半屏（长邮件靠它读），光标落在最上面那封。
- 同时发现：`choose` 重读列表时不带搜索（读列表有两份代码），搜索后按 j 列表变回全部——收敛为 `read_threads`；搜索结果里没有原来选中的会话时，回车打开的是看不见的那一个、j 从它的位置算起跳过第一条、e/U/r 会作用在看不见的会话上——改为只认列表里看得见的那一个，没有就从第一条起；U 出错时的提示被"已标为未读"盖掉——改正。按 g 回到第一个附件时标题被滚出——第一个时滚到顶。
- 实机（`fake_mailbox` 新加一封 25 个附件的信）：窗口 520 高，j 12 次后选中的"王工"在列表底部可见；k 回到第一封、内容滚到顶；Ctrl+d 下半屏；搜"诊断"后 j 选中第一条、列表仍只有 2 条；搜"scans"回车打开"25 scans"；附件 j 24 次后 scan-25 在底部可见，g 后标题和 scan-01 都可见。
- 验收（前面的发现都不计数，之后连续三轮干净）：不变量（keys.rs 里 `self.chosen` 只剩两处，都是算看得见的那一个；每处光标移动都有对应的滚动；380 通过 0 失败）；静态（fmt、workspace clippy 0，docs/site/scripts 0 失败，隐私 0，CRLF 0）；可复现（测试连跑 3 次，哈希 `3F-2D-BC-66-58-71`，每次 380 通过 0 失败）。

## 2026-11-28 · CI 提速：release 四个系统同时构建，Windows 用 main 的缓存，每个任务有超时

用户："看看能不能用这个skill加速ci"（actions-speedup），看完报告后："按推荐来把"。

诊断（`ci_diagnose.py`，最近 60 次运行；首次成功的运行才计时）：

- release：从建立到结束中位数 27m29s（n=9，样本少）。`unix` 写了 `needs: windows`，三个系统要等 Windows 任务结束才开始：0.9.4 的 Windows 05:40:52–05:57:44，其余 05:57:47 才开始。
- release 的 4 个任务在 0.9.3、0.9.4 两次都是 "No cache found"，Build 10–15 分钟。原因：标签上的运行只能读 main 的缓存，release 的缓存键在 main 上从没存过；每个标签又存约 3 GB 只有它自己能读的缓存，仓库缓存合计约 10.3 GB，到了 10 GB 上限，会挤掉 main 的 CI 缓存。
- CI：中位数 13m42s（n=32），最慢的是 Windows（13m32s）。Tests 315 秒里编译 262 秒、运行 53 秒，其中 mail 的 27 个测试在 Windows 上 31 秒（macOS 0.9 秒、Linux 0.5 秒）。
- 线索：PR 运行不取消——不适用（37 次全是 push）；cargo-about、cargo-deb 每次编译——排除（日志 "already installed"，来自缓存；66 秒是生成许可证清单）；apt——确认 30 秒，GPUI 要这些头文件；release 缓存键不变——确认有缓存问题，原因是标签范围（上面），不是键。

改了什么（一个改动一个提交）：

1. `7a4586c`：先等 CI 通过并建一个草稿 Release；四个系统同时构建、各自上传；最后一个任务数到 18 个文件才发布，再把 scoop/winget 清单提交到 main（清单由 Windows 任务作为 artifact 传过去；仓库 `eol=lf`，在 Linux 上提交不会带入 CR）。以前 macOS/Linux 的文件要在已公开的 Release 出现后约 12 分钟才上传完。
2. `7b8bb5e`：Windows 任务 `shared-key: build`，和 CI 在 main 上的 Windows 缓存同一个键（日志里两边只有任务名不同，环境哈希 a276d52a、lock 哈希 3a7f7f73 相同）；所有任务 `save-if: false`。macOS/Linux 不共用：release 用 `--target`、Linux 是 22.04（CI 是 24.04，共用会让编译脚本在旧 glibc 上出错）。
3. `3b80964`：每个任务有 `timeout-minutes`（CI 60、release 100/60/60/15、pages 10）。

检查：scripts-check 0 失败（4 个工作流，45 项）；三个提交的 release.yml 各自能解析，任务为 draft、windows、unix、publish；github 上下文只出现在 `env:` 里；权限不变；没有 `pull_request_target`、`workflow_run`。actionlint 没跑：下载它的命令被权限拒绝，没有绕开。

未在真实运行上验证：release 只在打标签时运行，下次发版时核对——草稿建立、四个任务同时开始、Windows 日志里 "Restored from cache key v0-rust-build-Windows_NT-…"、18 个文件后才发布、清单提交到 main，以及总时长（估计约 13 分钟）。gh 按标签找草稿 Release 的行为也在那时确认。
## 2026-11-28 · 0.9.4：邮件全键盘操作、附件、抄送和新邮件；全选；侧栏换键

发布：CI 三个系统全绿（b7d65ca）；标签 `v0.9.4`；release 成功（共 29 分钟：Windows 任务 17 分钟，另外三个系统按 `needs: windows` 等它结束才开始；起初误记为 runner 排队，看任务起止时间后更正），Release 18 个文件，正文写了改动和迁移方法（迁移命令在临时配置上实测：直接改 agents 被拒，先改 select_all 再改 agents 成功）；formula 3/3、Scoop 1/1 哈希一致；线上 index 有 0.9.4 三处、无 0.9.3，印章 92 SETTINGS，site.js 同步。

用户："现在邮箱界面只能鼠标点击吗？不能用按键操作吗？"，要一套类似 keepane dashboard 的按键：分区、NORMAL/INSERT 模式、选中邮件内容复制或引用、抄送、添加联系人时列出联系人、查看附件。HTML demo（`keys-demo.html`）看过后："html的demo可以，就这样做吧，做完发版"。同一轮里用户指出 Ctrl+Shift+A 开侧栏和"全选"冲突，选了 Ctrl+Shift+J。

做了什么：

- 四个区 [1] 邮箱和筛选、[2] 会话列表、[3] 会话、[4] 写信；1–4、Tab、h/l、鼠标点击切换；当前区有框；底部状态行显示模式、区和这个区的键，`?` 列出全部。键位见 README 的 "By keys"。
- 写信：To/Cc 是联系人小块，输入时按往来次数列出联系人（`Store::contacts`，从所有邮件的 from/to/cc 统计，去掉自己的地址），↑↓ Enter 选；新邮件有主题，从当前显示的邮箱发出，自成一个会话（`send_new`）；回复可以改收件人（`send_answer_to`）。所有发信都先确认（Ctrl+Enter、Send、S、草稿的 Send）。
- VISUAL 按字选、按行选，y 复制，`>` 引用进回复。U 标为未读并告诉服务器（`seen_told=2`，`-FLAGS (\Seen)`）。e 归档、D 丢草稿可以 u 撤销。
- 附件：t 列出，Enter 用系统程序打开，s 存到 Downloads（不覆盖同名），p 在窗口里看图片或文本。第一次从服务器取（`UID FETCH BODY.PEEK[]`），之后用 `mail-files/` 里的。
- 终端：Ctrl+Shift+A（macOS Cmd+A）全选，含历史；侧栏改为 Ctrl+Shift+J（Cmd+Shift+J）。设置项 92 个（`keys.select_all`），网站印章随之改为 92。

定性：

- 新功能，不是修 bug。中途发现的问题逐条定性：
- 草稿 Edit（鼠标）不建立回复，To 为空发不出：共性（同一动作两条路径不一致），收敛为 `edit_draft` 内部先 `start_reply`，E 键和按钮共用。
- 草稿的 Send 按钮直接发出，其他发信都先确认：共性，收敛为 `ask_send_draft`，S 键和按钮共用。
- 存到 Downloads 用了发件人给的文件名：`../x`、`/etc/x` 会写到别处（安全问题）。共性：缓存那一处已经清理，这一处漏了；改为两处都用 `unifyterm_mail::safe_name`，并加测试（4 种越界名都留在目录内、同名不覆盖、空名）。
- 附件缓存不是原子写：边界遗漏，改为先写 `.part-…` 再改名。测试只能证明临时文件不会被当成缓存、写完会改名；"中途停下不留半截文件"由先写后改名的写法保证，这一点是推断。
- 回复发送中开始写的新信，发完会被清空：边界遗漏，改为只清掉发出去的那封（`Compose::same_mail`），有测试。
- 只有一个邮箱时 [1] 的光标落在不显示的 All 上：边界遗漏，加 `box_at`。

新 bug 风险评估：原来"在邮件界面直接打字就是回复"的行为没有了，改为 r 或点击回复框；NORMAL 不用的键不再被吞掉，交给窗口（Ctrl+Shift+M、Ctrl+Tab 照常）。添加邮箱的表单仍走原来的按键路径。发信、未读、附件都在 `fake_mailbox` 上实测过。

验收（前 5 轮有发现，之后连续三轮干净）：

1. 实机第 1、2 次：遮罩没铺满窗口（`inset_0` 改为 `top_0/left_0/size_full`）；写信时搜索仍抢输入（新增 `typing_search`，只在 [2] 的 INSERT 里）；换会话后旧回复还在；插入符单独折行。第 3 次：搜索框没有输入处理器；帮助卡片超出窗口。都改掉，不计数。其间两次失败是检查脚本的错：`{KEY:?}` 发的键码不对（给 shot.ps1 加了 SLASH、PERIOD、COMMA），点击坐标没扣标题栏 30 像素。这两次照规则不重计。
2. 静态审读：草稿 Edit 不建立回复。不计数。
3. 不变量：草稿 Send 不确认。不计数。实机核对：Send 按钮弹确认，Edit 带出 To=Alex Chen。
4. 边界：Downloads 文件名越界。不计数。
5. 并发和错误路径：附件非原子写；发送中开始的新信被清空。不计数。
6. 不变量（干净）：发信函数 2 个，各只有 1 个调用方，都在确认之后；确认入口 4 个；`typed_mut` 2 个调用方都受 `takes_text` 约束；`handle_input` 3 处，都只在对应的输入框激活时注册。测试 375 通过 0 失败（config、mail、unifyterm、ut）。
7. 端到端（干净）：实机发新信（c，To 选林晓，主题 keys test，Ctrl+Enter，y），列表出现新会话，Sent 2→3；回复 "second line"，Sent 3→4，To answer 12→11。此前一轮的 3 个变异（联系人不排除已选、VISUAL 少一个字、`server_seen` 不跳过 `seen_told=2`）都被测试抓到，文件按字节还原；全选后空行像素 23,23,22 → 60,59,56。
8. 可复现（干净）：4 个 crate 的测试连跑 3 次，10 个套件的结果行哈希相同（`64-FD-15-DF-AB-D8`）；fmt、workspace clippy 0；docs-check、site-check、scripts-check 0 失败；隐私 0、CRLF 0。

另：0.9.3 的文档提交（70fa37c）CI 在 Windows 上失败，`agents::tests::the_command_is_run_and_its_trouble_named` 得到 TooSlow：用 findstr 读文件，产品的超时是 1 秒，忙碌的 runner 启动程序超过了 1 秒。判断为外因：失败的数据就是"超时"；a9ad0f8 没有改 agents.rs，同一测试通过。加固测试：只在 TooSlow 时重问，最多 3 次，其他回答照原样比较。变异（文件里的 pane 改成 %4）仍被抓到；agents 测试连跑 3 次 8/8。

## 2026-11-28 · 0.9.3：邮箱界面跟着窗口宽度排

发布：CI 三个系统全绿；标签 `v0.9.3`；release 成功，Release 18 个文件。keepane 维护者在 #unifyterm-keepane 转达用户的要求（用户随后确认
用户："为什么邮箱界面排布不会随着窗口大小自适应？全屏后更明显，mac 样式也直接乱了"。

定性：共性，结构缺陷。0.8 为了让折行的文字量对高度，给会折行的气泡和草稿框写死了 560 像素宽，列表写死 300；"会不会折行"按固定 56 个字符猜。全屏时气泡不长，右边空着；窄窗口时 560 比对话区宽，被挤出、压住；Mac 字体宽，按字符数猜错的机会更多，高度量错就压到下一个气泡（Mac 上的原因是推断，待用户截图或在 0.9.3 上确认）。和 0.9.1 修的是同一个根：文字要有确定的宽度，但宽度应由窗口算出，不是常量。

修法：每次绘制按窗口宽度算 `Widths`：列表取窗口的 26%，在 240 到 340 之间；气泡最宽取身边空间的 80%，不超过 880（再长的行难读）、不小于 200（除非空间本身更小）。会折行的气泡和草稿框都用这个宽度；"会不会折行"按"半角字符估 8 像素"乘字数和气泡宽度比，估宽不估窄：猜错只会多给宽度。

验收（三轮）：

1. 静态：fmt、clippy 0；docs-check 0 失败；隐私 0、CRLF 0。
2. 通路：unifyterm 160 项（新加 2 项：宽度在窗口 640、1100、1920 时的值和边界，折行的猜测随窗口变）；实机 700、1100、F11 全屏三种宽度，加一封中英混排的长邮件：窄时在对话区内折行、高度对；全屏时气泡宽到 880 停下。
3. 换视角：clay 主题、640 宽、长邮件下面一份长草稿：草稿框跟着窗口宽，按钮在字下面，无越界无重叠；重复测试 160/0。
## 2026-11-28 · `ut view` 在 keepane 的 pane 里用 kitty 图片（3cfe2ed，未发版）

用户在 keepane 那边定了"改（推荐）"。keepane 0.99 起收下 kitty 图片：和 pane 的文字一起保存，在能显示的终端里显示，不能显示的终端里显示一个标签。图片开着时，pane 里有 `KEEPANE_GRAPHICS=kitty`。原来 `ut view` 在 pane 里看到的是 `TERM_PROGRAM=keepane`，用半块字符画。

做了什么：`choose()` 新增一条规则：`TERM_PROGRAM=keepane` 并且 `KEEPANE_GRAPHICS=kitty` 时选 kitty。kitty 图片关掉时 keepane 不设这个变量，仍用半块字符，和原来一样。只有 keepane 的 pane 才认这个变量：别的程序里出现它，不选 kitty。图片本来就转成 PNG 再发，外层终端只要能显示 kitty 图片就能看到。

定性：边界遗漏（新出现的一种环境），就地补一条规则。新 bug 风险：这条规则排在已知终端之后、Windows Terminal 之前；原来的输入结果都不变，测试里逐条核对过。

验收（第一轮有发现，之后连续三轮干净）：

1. 真 pane（keepane 0.99 开发版，临时 server，cmd）：选了 kitty；`kitty-graphics off` 后选半块字符。发现：`--verbose` 的说明文字括号里又套了括号，`kitty (… (KEEPANE_GRAPHICS=kitty))`。改成 `kitty (a keepane pane, which keeps kitty's pictures: KEEPANE_GRAPHICS=kitty)`。不计数。
2. 静态 + 测试：fmt、clippy 0；ut 的测试 Windows 118 + 4 + 4 + 3、Linux（WSL）113 + 3 + 4 + 3，全过；文件开头的表和代码一致，别的文档没有列这条规则。
3. 通路：3 个变异都被测试抓到：去掉这条规则；不读 `KEEPANE_GRAPHICS`；不看 `TERM_PROGRAM`。文件都还原（字节核对）。真 pane 里说明文字是新的，图片下面有 9 行空格子，就是 keepane 收下的图片（capture-pane 把图片的格子当作空格）。
4. 可复现：`--mode kitty/half/ascii` 的输出各连跑 3 次，逐字节相同（81164、5495、147 字节）；view 测试连跑 3 次，结果相同。

## 2026-11-27 · 0.9.2：新的应用图标

发布（2026-11-28）：CI 三个系统全绿；标签 `v0.9.2`（推标签时一次 TLS 断开，重推成功）；release 成功，Release 18 个文件，正文写了改动；formula 3/3、Scoop 1/1 哈希一致；线上 index 只有 0.9.2，`mark.svg` 是横 U，`style.css` 名字一种颜色，封面和本地同大小。

用户："这个 logo 可以换一下吗？或者让 gpt 画一个手绘版本的"。ChatGPT 网页版画的三个手绘方案（原图手绘、墨水印章、粗笔）用户说"都不好……更简洁一点……配色也不要这么花"；之后我用矢量画了六个简洁方案、反 E 的五个、"看不看得出来是终端"的六个、横 U 的五个，用户定了 U1："横着的 U"：开口朝左、圆弧朝右（UnifyTerm 的 U，也是圆头的 >），后面一条红色下划线光标；暖黑底 `#171716`、米白 `#cecabe`、红 `#dd625e`，即默认主题 paper-dark 的颜色。

做了什么：

- `mark.svg`（512，四周留 8 像素，48 像素以上用）和 `mark-small.svg`（256，铺满、线更粗，32 像素以下用），各只有一个圆角方块、一条路径、一条下划线。PNG 256/512、ICO（16、20、24、32、40 用小图，48、64、128、256 用大图，各自渲染不缩放）、字标浅/深两张（B612 粗体，一种颜色）。换进 `packaging/icons/`、`docs/brand/`、`site/img/`。
- 网站：左上角标志、标签页图标（`mark.svg` 用小图）、视频封面和分享图 `promo-poster.png`（新图标，文字原样）；左上角名字不再把 "Term" 涂蓝。`tools/promo.ps1` 的片头和背景卡片改成 paper-dark 配色、名字一种颜色，以后的视频用新图标。PRODUCT.md 写新图标；DESIGN.md 里网站三种墨色改写为"来自第一版图标"。

过程中发现并修掉的：

| 问题 | 定性 | 修法 |
|---|---|---|
| `tools/verify.ps1` 的"程序文件带图标"按旧图标颜色数像素，换图标后必然误报 | 检查脚本的期望写死了旧颜色 | 改成数暖黑底和米白线；新编译的程序图标：底 821、线 84 像素（通过），旧规则 0 和 0 |
| 网站左上角名字的 "Term" 还是蓝色，和单色字标不一致 | 个性 | `.brand__name b` 用同一颜色 |
| 写 SVG 时 Python 文本模式写成了 CRLF；改 DESIGN.md 时我的批量替换命令又一次没生效 | 写法问题 | 改成 LF；DESIGN.md 用逐处编辑；改版本号改成每处单独替换、找不到就停 |

验收（三轮）：

1. 静态：编译通过（新 ICO 嵌入程序文件）；site、docs、scripts 检查 0 失败；隐私 0、CRLF 0；5 个 SVG 都能按 XML 读；图标文件里没有旧颜色。
2. 通路：程序文件里的 32 像素图标按新规则通过；网页上 "Unify" 和 "Term" 计算出的颜色相同（rgb(236, 231, 214)）；标签页图标、封面（1280×720）能加载。（一次我的检查脚本多写了一行报错，数据在报错前已打出，改脚本后只重跑这项，结果相同。）
3. 可复现 + 边界：重新生成的两个 SVG 和仓库里的逐字节相同；5 张 PNG 尺寸对、四角透明、中间不透明；两个 ICO 都是 16、20、24、32、40、48、64、128、256。

遗留：已发的宣传视频片头里还是旧图标（重录才会换）；生成 PNG/ICO 的脚本在本机临时目录，没有进仓库（SVG 简单，可以手改后再渲染）。
## 2026-11-27 · 0.9.1：窄窗口里添加表单的文字重叠

发布：第一次推送（cf7d6e1）前的网站检查报了"页面有 0.9.0 也有 0.9.1"，我的脚本没在失败处停下就推了；原因是改网页版本的那行参数写错，site.js 的印章文字没改到。补提交 aa3074b 后网站检查 0 失败，CI 三个系统全绿。推标签时一次 TLS 断开（网络，重推成功）。release 成功，Release 18 个文件，正文写了修了什么；formula 3/3、Scoop 1/1 哈希一致；线上 index 和 site.js 只有 0.9.1。

用户："我在 mac 上打开 mail 界面的时候，点击 sign in the browser 这个选项，下面的 Please Sign in the below 和 connection 那一栏的按钮样式都重叠了"。

定性：共性，结构缺陷。GPUI 里横排容器中的文字不给宽度时按一行量高度，画的时候却会折行，折出的行压到下一栏（0.8 的气泡是同一个原因，当时只修了气泡）。全量找出同类：登录码框的提示（用户看到的那处）、登录方式卡片的标题行（窄时标题越出卡片）、邮箱列表上的同步状态（长报错越出 300 像素的列表）。修法：横排里的文字 `flex_1` + `min_w_0`；卡片从 230 像素起长，放不下就一行一张；Connection 一行可折；同步状态一个邮箱一行。正常宽度下的样子不变（两张一行，截图核对）。

复现：Windows 上把窗口压到 620 宽，卡片标题越出边框（同一类问题）；Mac 上的原样（字体更宽，提示折行）没有在这台机器上复现，Mac 上的结果是推断，待用户在 0.9.1 上确认。没有在用户的 Mac 上自动操作窗口：要往前台程序里送按键，会打进用户正在用的程序。

验收（三轮）：

1. 静态：fmt、clippy 0；docs-check 0 失败；隐私 0、CRLF 0；旧写法无残留。
2. 测试 + 通路：unifyterm 158 项全过；700 宽窗口里用表单加第三个邮箱，同步、显示、`ut mail account remove` 都正常。
3. 换视角：clay（浅色）主题、640×600、一个连不上的邮箱：长报错在列表里折成两行；Outlook 那页的提示折行后框跟着变高，不压 Connection。重复测试 158/0。
## 2026-11-27 · 0.9.0：多个邮箱、在邮箱界面里添加、Outlook 浏览器登录

发布：第一次推送（54249bb）CI 在 Windows 上失败（见下表"后台写入"一行），修好后 f16f88d 的 CI 三个系统全绿；标签 `v0.9.0`，release 工作流成功（中途 `gh run watch` 两次网络 EOF 断开，流程本身没断，换成容忍 EOF 的轮询），Release 18 个文件，正文换成这一版的改动说明；Homebrew formula 3/3、Scoop 1/1 哈希和 Release 的 `.sha256` 一致（第一次核对时我的脚本把分行的 base64 逐行解码，读错了文件，不是清单的问题，改脚本后重核）；网页显示 0.9.0、91 项、新邮箱截图（61486 字节，和本地一致）。

用户："只支持一个邮箱吗？同时有多个呢？"、"对于 outlook 这种 oauth2 认证的，是否需要支持"、"最方便应该是进入邮箱界面，然后添加，添加的时候可以选择方式。原来加邮箱命令也可以"、"就在面板里写吧……其他按推荐来"、"我怎么区分收件箱和已发送"（定为四个筛选：全部 / 未读 / 待我回复 / 我发出的）、"做完发版，然后更新网站里的邮箱截图"。

做了什么：

- 设置：`[mail.accounts.NAME]` 一个邮箱一张表（地址、服务器、登录名、密码命令、代理、天数、登录方式各自设）；`[mail]` 里原来的写法算第一个邮箱，名字取域名第一段。新增 `mail.auth`（auto / password / oauth2）、`mail.oauth_client_id`、`keys.mail_add`（Ctrl+Alt+Shift+M），共 91 项。同一地址设两次、名字不合规、缺地址都在读设置时拒绝。`File::set_mailbox` / `remove_mailbox` 写表、删表，保留注释和原有顺序；改第一个邮箱时把它挪进自己的表。
- 存储：`mail.db` 升到第 2 版，每封信、每个对话、每个文件夹、每条状态都记属于哪个邮箱（地址）；同一封信在两个邮箱里各存一份。第 1 版文件打开时原地迁移，旧行由 `[mail]` 的邮箱接收，不重新下载。`threads` 新增「待我回复」「我发出的」两种筛选。
- 同步：每个邮箱一个线程、一把锁（`mail-<地址>.lock`）、一条状态；一个出错不影响别的。回复从对话所在的邮箱发出。`mail.on_new` 多一个 `{account}`。
- OAuth2（微软）：设备码登录（`/devicecode`、`/token`，可走邮箱的代理），刷新令牌分段存钥匙串，访问令牌在进程里缓存、快到期时自动换；IMAP 用 `AUTHENTICATE XOAUTH2`，SMTP 用 `AUTH XOAUTH2`。Outlook.com 等域名自动选 OAuth2，服务器 outlook.office365.com:993 / smtp-mail.outlook.com:587（来自微软的 Outlook.com 设置页）。用户让我注册了 UnifyTerm 的微软应用（Microsoft Entra，用户登录后由我操作）：名称 UnifyTerm，账户类型"任何 Entra ID 租户 + 个人 Microsoft 帐户"，打开"允许公共客户端流"，不设重定向 URI、不建密钥。编号写进 `CLIENT_ID`；`mail.oauth_client_id` 留给自己注册了应用的组织。注册后用这个编号向微软的 `/devicecode` 申请过一次，拿到登录码和 `https://login.microsoft.com/device`（没有登录，没有令牌）。
- 窗口：左上角邮箱名（全部混排，对话带邮箱标签；右键：重新登录 / 修改 / 移除，移除要点两次）；四个筛选；`+` 或 Ctrl+Alt+Shift+M 在右栏打开添加表单：按地址识别服务器、推荐登录方式（授权码 / 浏览器登录 / 手动服务器 / 程序给密码），直连或代理，"测试并添加"逐项显示连接、登录、已发送文件夹、SMTP，全部通过才写设置和钥匙串，失败把那一步的原因写在底部。没有邮箱时打开邮件界面就是这个表单。
- `ut mail account add/list/remove`，`login`/`logout`/`sync`/`list`/`search` 加 `--account`，`list` 加 `--waiting`/`--mine`；`ut mcp` 的 `mail_threads` 加 `filter`、`account`。README、skill、网页（版本、91 项、邮箱一句和限制一条按事实改；邮箱截图换成两个邮箱的新图）。版本 0.9.0。

过程中发现并修掉的（发现问题的轮不计数）：

| 问题 | 定性 | 修法 |
|---|---|---|
| 两个邮箱同时同步，状态行出现 `database is locked` | 共性（store 里 5 处先读后写的事务），结构缺陷：默认 DEFERRED 事务在另一个写入者提交后升级为写会立即失败，0.8 只有一个写入者时成立的前提失效 | 所有写事务收到 `writing()`，一律 IMMEDIATE；8 线程×300 次并发写的测试：改回 DEFERRED 时复现同样的报错，IMMEDIATE 通过 |
| 窄窗口里四个登录方式一行一个 | 个性，边界遗漏（固定 312 像素宽） | 改成按比例宽 |
| 加完邮箱后右边还停在旧对话；筛选为空时右边仍显示列表里没有的对话；加完后沿用 Sent 筛选 | 共性（"选中的对话必须在列表里"这个不变量在三个入口没执法） | 切邮箱、换筛选、加完邮箱都重新选，列表空时清掉 |
| 授权码错时底部只写 "nothing was kept"，原因在被挤出视野的步骤列表里 | 个性 | 失败那一步的原因写进底部提示 |
| 第一轮静态检查：rustfmt、clippy `single_match_else`、`crates/mail/Cargo.toml` 混进 CRLF | 写法问题 | 修掉；换行检查改成只看文本文件 |
| 推送后 CI（Windows）失败：并发测试 `seen: database is locked` | 共性（所有后台写入：同步、状态、发信），结构缺陷：界面和后台共用 5 秒等待；而且每次打开都开写事务查版本，打开本身就抢写锁 | 后台连接 `open_background` 等 60 秒、界面仍 5 秒，等待在打开前就设好；版本相同时只读不写，新建和迁移才拿写锁。本机同时跑 4 份这个测试：修前 4/4 失败（报错来自打开），修后 4/4 通过 |
| docs-check 把 `examples/` 里的测试用环境变量当成要写进 README 的变量 | 检查脚本的期望写错，不是代码的问题 | `examples/` 和 `tests/` 一样排除 |

我自己的两次失误（已恢复，记下）：一次命令里误带 `git stash` 把 store.rs 的改动收进了 stash，立刻 `git stash pop` 恢复并核对；一次修 CRLF 时把 `site/img/mail.webp` 当文本重写，从原始截图重新生成，大小和第一次一致（61486 字节）、能解码。

验收（最后一次改代码之后，三轮各换视角）：

1. 静态一致性：fmt、clippy `-D warnings`（config、mail、ut、unifyterm 四个包）退出码 0；docs-check、site-check、scripts-check 各 0 失败；第三方许可证清单最新；diff 里隐私词 0 处；改过的文本文件 CRLF 0 个；webp 能解码；新设置都有人读（`keys.mail_add` 绑在 main.rs，`oauth_client_id` 在 mail/lib.rs）。
2. 测试 + 机制通路：unifyterm 158、config 46、mail 25 + 7、ut 118 + 4 + 4 + 3，全过。实机（两个本机假邮箱）：添加第三个邮箱（手动服务器）→ 写进设置、开始同步、标签栏 ✉ 5 = 全部 5、无锁错误；`ut mail account remove third --yes` 后设置和钥匙串都无残留；授权码错时底部写出 `[AUTHENTICATIONFAILED]`，设置和钥匙串都没有写入。
3. 可复现 + 边界：mail 测试连跑 3 次，3 次都是 25/0、7/0；没有任何邮箱时 Ctrl+Shift+M 直接是添加表单，Esc 回终端，不建 `mail.db`。

CI 失败修好、写进应用编号之后，又做三轮：

1. 静态：fmt、clippy 0；docs、site、scripts 检查 0 失败；隐私 0、CRLF 0；编号只在 `oauth.rs` 一处。
2. 测试 + 通路：各包全过（158、46、25 + 7、118 + 4 + 4 + 3）；`ut mail account add work someone@outlook.com` 用内置编号从微软拿到登录码，10 秒后中止，设置文件仍是空的。
3. 可复现 + 压力：mail 测试连跑 3 次都是 25/0、7/0；并发测试同时 4 份、重复 3 组，12/12 通过。

遗留：Outlook 浏览器登录对微软只验证到拿到登录码，完整登录、收发等用户发版后用真实账号实测；macOS、Linux 的界面没看过。
## 2026-11-27 · 0.8.0 发布；第三支宣传视频，发到 B 站和 YouTube

发布：CI（4e496b8）三个系统全绿；标签 `v0.8.0`，release 工作流成功，Release 18 个文件；Homebrew formula 3 个哈希、Scoop 1 个哈希和 Release 的 `.sha256` 一致（第一次读哈希时有一个文件网络 EOF，换 `gh release download` 重读后 3/3）；网页显示 0.8.0，有"终端旁边的邮箱"一节。

视频（用户："把之前到现在的新功能再做一个视频……这次可以用 chatgpt 网页版生成文案"）：

- `tools/promo.ps1 -Cut third`：8 段（片头、17 套主题和哦鲸鲸、换角色、提示符、邮箱、Agent 草稿、新邮件提示、邮件设置和代理、结尾）。邮件用 `fake_mailbox`（本机假服务器），设置段的 `me@example.com` 没有已知服务器，所以不会连任何真服务器。
- 文案：ChatGPT 网页版按事实和场景写。核对后改了 4 处：新邮件写成"桌面通知"（实际是窗口里的提示）；YouTube 标题、简介、标签是中文（改成英文，内容不变）；设置段 "Automatic email setup" 说过头（改成"常见邮箱只要填地址"）；提示符补"打开后"（要 `prompt.enabled`）。
- 录制中改的：草稿"发送"按钮的坐标先猜错（点在空白处），从试录画面算出 (897, 508)；新邮件来得太早时窗口第一次读邮箱就看到它，不弹提示（来信改到 16 秒）；点提示时提示已消失，改成按 Ctrl+Shift+M（新邮件最新、自动选中），旁白相应改成"按快捷键或点提示"；这一段改成 80 毫秒一帧，提示在视频里停约 2 秒（原来约 1 秒）。
- 结果：87.2 秒；最响处 -4.4 dB（中）、-4.6 dB（英）；每 5 秒一帧逐张看过，提示符只有 `U:/`，没有本机路径。
- 发布：YouTube 公开 https://youtu.be/tLe2dmZq1E0 （oEmbed 读到标题；10 个标签，一个拼错的标签删掉了）；B 站 BV13V1WzDE6b，分区科技数码（tid 231，和前两支相同），封面是片头卡片，状态"开放浏览"。
## 2026-11-27 · 0.8.0：邮件

用户："加一个新的功能，就是用户在终端配置邮箱……结合 agent"；看过两版 demo 后定下：当前窗口里用快捷键在终端和邮箱之间切换，不绑定 keepane；之后又要"每个邮箱支持代理或者直连"、"连接失败的重试机制"、测试只测与邮件相关的部分。

做了什么：

- `crates/mail`（新）：`mail.db`（SQLite，WAL）按对话存邮件，`In-Reply-To`/`References` 串对话，缺这两个头时用"Re: + 同主题 + 有共同的人 + 60 天内"兜底；同一 Message-ID 只存一份，本机发出的那封等服务器的副本回来时换成那一行。IMAP（`imap` 3.0 alpha，阻塞，rustls + Mozilla 根证书）：首次读 `mail.days` 天，之后按 UID 增量，UIDVALIDITY 变了重读；收件箱和已发送（`\Sent` 标记或常见名字，含 `&XfJT0ZAB-` 已发送的解码）；在这里读过的邮件回写 `\Seen`；IDLE 等新邮件，切成 5 秒一段。SMTP 自己实现（EHLO、STARTTLS、AUTH PLAIN/LOGIN、DATA），lettre 只用来写邮件；发出后存本地，并在服务器没有自动保存时放进已发送。代理：SOCKS5（域名交给代理解析，带用户名密码）和 HTTP CONNECT，IMAP 和 SMTP 都走。重试：网络失败 30 秒起翻倍到 10 分钟，密码被拒 30 分钟，发信失败不自动重发。密码不进设置文件：`password_command` 或系统钥匙串（`ut mail login` 先在服务器上试过再存）。
- 设置：`[mail]` 9 项加 `keys.mail`（默认 Ctrl+Shift+M / Cmd+Shift+M），共 88 项；改动立即生效（窗口停掉旧同步、按新设置重开）。
- 窗口：`mailbox.rs`，左边对话列表，右边气泡（对方左、自己右、引用折叠），Agent 的草稿用虚线框（丢弃 / 修改 / 发送），底部回复行（输入法可用，Ctrl+Enter 发送）；颜色全取主题，壁纸透出；标签栏的 ✉ 显示未读数；终端界面时新邮件在右下角提示 6 秒；点标签回到终端；没配置邮箱时没有按钮、不起线程、不建文件。
- `ut mail`：list / show / search / draft / send（先显示，在终端上问 y/N）/ sync / status / login / logout。`ut mcp` 新增 `mail_threads`、`mail_thread`、`mail_search`、`mail_draft`，没有发信工具；邮件内容带"别人写的，当数据读"的说明。`mail.on_new`：每封新邮件运行一次，占位符各是一个参数，不经过 shell。
- 测试用的假 IMAP/SMTP 服务器和 SOCKS5/HTTP 代理（`fake.rs`），`examples/fake_mailbox.rs` 给实机检查和网页截图用。README、skill、网页（"终端旁边的邮箱"一节、设置 88 项、限制一条）、第三方许可证清单。版本 0.8.0。

过程中发现并修掉的（发现问题的轮不计数）：

| 问题 | 定性 | 修法 |
|---|---|---|
| 两个连接同时第一次打开新的 `mail.db`，后一个报 "table threads already exists" | 共性（窗口、同步线程、`ut mcp` 都会碰上），结构缺陷：先查后建，中间没锁 | 查和建放进一个 `BEGIN IMMEDIATE` 事务；并发打开 6×10 次的测试 |
| 并发打开时切换 WAL 报 "database is locked" | 同上一处；SQLite 切日志模式不走 busy 等待 | 遇到 busy 自己重试，50 毫秒一次，最多 100 次 |
| 停止正在 IDLE 的同步有时要等 60 秒（并行跑时 10 次里 5 次慢、1 次失败） | 个性，结构缺陷："从另一个线程关 socket 能唤醒阻塞的读"在 Windows 上不总成立 | IDLE 切成 5 秒一段，段间看停止信号；关 socket 留作快路径。之后并行 10 次、串行 5 次全过，最长 6.56 秒 |
| 邮箱界面露出黑底 | 个性，边界遗漏 | 和终端一样画主题底色，有壁纸时透出 |
| 折行的气泡和草稿框高度算少，按钮压在边框上 | 共性（所有会折行的气泡） | 会折行的气泡和文字给定宽度 |
| clippy：bool 参数、示例程序太长等 | 不是行为问题 | 改成枚举、数据表 |

不是代码的问题（照规则记下，那几轮仍不计数，按代码问题处理）：截图脚本里按键顺序、点击坐标写错（截图坐标含 31 像素标题栏），新邮件到达前就截图——都改脚本重拍。"测试抢端口"一度被我当成 60 秒停顿的原因，改掉后停顿还在，证明推断错了，真正原因是上表第三条。

验收（最后一次改代码之后）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性 | fmt、全工作区 clippy `-D warnings`、`docs-check`、`site-check`、`scripts-check`、`notices -Check` | 全部 0 问题；设置 88 = README 88，按键 30 = 30 |
| 2 | 机制通路（真实窗口，debug 版，假服务器） | 打开邮箱、Agent 草稿（`ut mail draft --by claude`）、终端界面时来新邮件、回复并 Ctrl+Enter 发送、点标签回终端；另跑 whale 主题和"没配置邮箱"两次 | 截图 11 张都对；新邮件 6 秒提示出现，✉ 1→2；发出后列表最新一条是自己的回复，`ut mail list` 对得上；没配置邮箱时无按钮、`mail.db` 和 `mail.lock` 都不存在 |
| 3 | 可复现性 | 邮件 crate 测试连跑 3 次；config、ut、unifyterm 测试 | 21+5 三次全过；154、44、118、4、4、3 全过 |

只测了与邮件相关的部分（用户 2026-11-27 同意）：终端没有改动，和邮件的接触点（默认按键、`[mail]` 读取、窗口切换）各有一项检查。

遗留：没有在真实的 QQ、163、Gmail 上试过（需要用户的账号）；macOS 和 Linux 只编译和跑测试；回复行只能在末尾输入和退格；附件只列出名字；不支持 OAuth2（Outlook.com）。
## 2026-11-27 · 网页更新：主题一节、新截图、新视频

用户："网站也更新下吧，有点老了"；看过本地页面后"可以，提交推送吧"。

做了什么：

- 新增"主题和角色"一节：17 套主题、`ut theme`、自己的主题文件、提示符；8 个角色主题可切换，大图是真实窗口截图（演示盘 `U:\`，开着侧栏，WebP，8 张共 345 KB）。
- "命令辅助"补上 0.3.0 以后的功能：命令清单（OpenCLI）、`#` 一句话生成命令、模型来源。
- 7 张功能截图和演示视频用当前程序重拍（`tools/promo.ps1 -Stills`），旧的是 0.2.4 的界面、视频里是 0.1.0。README 的 GIF 换成同一版。
- 数字：设置项 61 → 78（`ut setting list` 78 行）；实机检查 182 → 183（`verify.ps1` 的 `Report` 行比 0.7.0 多 1 行，是本次加的 `theme-tokyo`；推断，没有跑全量数）；单元测试 401 不变（`#[test]` 标注数 407，和 0.7.0 一样）。页脚版本 V0.1.0 → V0.7.3。限制里加一条：主题、标签栏、侧栏只在 Windows 上人工看过。
- 文字比图长的段落，图片贴顶并 `sticky`；`.page` 用 `overflow: clip`（不支持的浏览器退回 `hidden`，只是不吸顶）。
- `tools/promo.ps1`：第 10 段"有新版本"写死 0.3.0，0.7.3 起它不再比当前版本新，提示不出现；改成当前版本的下一个小版本。设置页截图去掉写死的 tokyo-night 背景色。

验收：

| 视角 | 做了什么 | 结果 |
|---|---|---|
| 静态一致性 | `site-check`、`scripts-check` | 8/8、2/2 通过；首次访问 995 KB（上限 1500） |
| 机制通路 | ego 浏览器：点 drake、方向键、切中文再切回 | 图、`aria-selected`、`aria-labelledby` 跟着变；从 drake 按右键回到 whale；中文说明随语言切换；8 张图都是 1264×791 |
| 边界 | 390 宽手机视口；深浅两色；1440 宽桌面截图 | 无横向滚动（scrollWidth 390）；看过截图 |

遗留：历史弹框标题行在 960 宽窗口里右边被截（"· Ta…"），是程序界面的事，没改。

## 2026-11-27 · 未发布：默认主题改成 paper-dark

用户："默认主题改成 paper dark 吧，不过现在不用发版"。

做了什么：`themes::DEFAULT` 改成 `paper-dark`；列表里默认主题排第一，`paper-dark` 挪到第一位。`Config::look` 没写主题名时，按默认名去找主题，和写了名字走同一条路（原来是只用设置自己的颜色，下面垫着窗口写死的 tokyo-night）。`ut setting` 的说明、README、`tools/verify.ps1` 的默认主题检查跟着改；原来那项检查"没指定主题时 bar 由程序推算"改成指定 tokyo-night 来测，这条行为还在。

验收（改动小，只测受影响的部分）：配置 43/43、`ut` 117/117、窗口 154/154，clippy、fmt、docs-check 干净。真实窗口（release 版，设置里不写主题名）：文字区 `#171716`、标签栏 `#121212`，是 paper-dark 的颜色。

不是代码的问题：`verify.ps1 -Section themes` 里"no theme named: Paper Dark"一项失败，读到的是 tokyo-night 的颜色。原因是脚本默认用 `target\debug\unifyterm.exe`，那是 2026-11-25 编的旧程序，这次只编了 release 版。用 release 版单独重拍这一项，通过（数字见上）。

## 2026-11-27 · 0.7.3：角色主题的背景图换成整屏大小

用户："感觉全屏的时候背景有点糊，是不是分辨率太低了"；看过方案后"按推荐来吧"（用 Real-ESRGAN 放大）。

定性：共性（8 套角色主题都一样），结构缺陷。一张 960×496 的图同时当侧栏图和背景图：侧栏只要 268×180，背景在 2560×1440 的屏幕上要放大 1440 ÷ 496 ≈ 2.9 倍。修法：背景用单独的大图，侧栏图不动。

做了什么：

- 数据：`themes::WALLPAPERS`（8 个，`<名字>-wall.jpg`），和侧栏的 `PICTURES` 分开；按名字找自带图时两张表都查。窗口自带的图 14 → 22，按文件后缀读格式（原来写死 PNG）。
- 图：8 张原图（1536×1024）用 Real-ESRGAN 的动漫模型（`realesrgan-x4plus-anime`，BSD-3，只在临时目录里用）放大 4 倍，缩回 3072×2048，再从下方裁成 16:9 的 3072×1728：裁掉的只是人物上方的空背景。原图 3:2 直接铺满 16:9 的窗口会上下各裁 7%，人物的脚会被裁掉（第一次全屏对比时看到的）。whale 的原图人物在右边三分之一，铺满窗口后被侧栏挡住一半，按侧栏图的做法把人物挪到中间再合成。JPEG，共 2.7 MB；程序 25.1 → 27.9 MB。
- 8 个主题文件：`wallpaper = "<名字>-wall.jpg"`。设置里写 `wallpaper = ""` 照旧能关掉。
- 测试：8 套角色主题的背景图是自带的 `<名字>-wall.jpg` 且能按名字找到；自带的 22 张和设置库的两张表一一对应；PNG 是 960×496，JPEG 是 3072×1728；每张的后缀都能读。

验收：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 机制通路 | 同一个 exe 全屏（F11，2568×1471）拍 twin：设置里 `wallpaper = "twin.png"`（旧）和主题默认（新） | 1:1 像素看脸部：旧图发糊、有块状噪点，新图线条和高光清楚；新图裁成 16:9 后人物完整 |
| 2 | 单元测试和文档 | 配置、`art`、`ut`；clippy、fmt、docs-check、许可证清单 | 43/43、2/2、117/117，其余干净 |
| 3 | 真实窗口 | README 截图重拍（演示盘） | whale 的背景图人物居中，没有被侧栏挡住 |

遗留：放大后的图比 2560×1440 大，4K 屏（3840×2160）全屏时仍要放大 1.25 倍。

## 2026-11-26 · 0.7.2：八套带角色的主题（whale 哦鲸鲸 等）

用户："可不可以增加一套鲸鱼娘的主题"；名字"主题名可以用 whale"，"显示用中文名"，"就叫哦鲸鲸吧"；"终端背景和侧边栏背景的这个例子，在 readme 里也展示一下"；"把 claude、gpt、gemini、grok、muse、glm 的二次元娘形象也分别做一套主题配置"；"默认带显示背景图吧"；"muse 和 glm 的主题图根本不是网上的二次元娘形象，都同化成鲸鱼了"，"还有 chatgpt 龙娘的也没有"；"现在的那个薄荷也挺好看，可以留着"；"能不能都用 q 版的"；"可以让他直接从网上找"。

0.7.1 没有发布：标签 `v0.7.1` 打在带旧图的提交上，发版跑到一半时用户指出图不对，发版取消，没有 Release；用户定"直接跳过这个 tag，0.7.2 就行了"。

做了什么：

- 8 个主题文件，各带一个角色的图：`whale`（哦鲸鲸，DeepSeek 鲸鱼娘，深海蓝）、`clay`（陶陶，Claude 橙发大小姐，浅色）、`mint`（薄荷，黑发挑染青绿）、`twin`（双子，Gemini 蓝紫猫耳）、`void`（虚空，Grok 金色双马尾，黑白）、`lyre`（缪缪，Muse，抱竖琴）、`prism`（谱谱，GLM 黑长发狐耳）、`drake`（龙龙，ChatGPT 白卷发龙娘，翡翠绿）。配色借原型的品牌色；名字和图都不用品牌名和标志。
- 图：whale 由 ChatGPT 网页版画；其余 7 张由群聊里的 blog 画，全部 Q 版。形象按网上公认的特征（萌娘百科、媒体报道）用文字描述，只取特征，画新图，不用、不描别人的图。原图 1536×1024，裁成 960×496（缩到宽 960 后靠下裁）。
- 第一版的问题和定性：共性问题。最初的画图描述没有参考网上的形象，凡是有公认形象的（ChatGPT、Claude、Grok）都对不上；给 blog 的参考图是 whale.png，它连长相也照搬，lyre、prism 成了换道具的鲸鱼娘。修法：查公认特征写进描述，不再给 whale 当参考，一起重画。
- 这 8 套默认显示背景图：`wallpaper = "<名字>.png"`、`wallpaper_opacity = 0.3`；设置里 `wallpaper = ""` 关掉。不设 `shine`：内置主题不替用户打开光效（已有测试守着这条）。
- 对比度（WCAG）：正文 13.2–16.8，次要文字 5.5–9.2；12 个彩色里最低的，深色 5.4–7.5，浅色 clay 3.3（亮色组）。
- 代码只加列表项：`BUILT_IN` 9 → 17，`PICTURES` 6 → 14，窗口自带的图 6 → 14；测试里的主题名单加 8 个；新测试：8 套带角色的主题有背景图且透明度 0.3，预览页的 6 套没有。
- README：主题 17 套；例子和截图 `docs/media/theme-whale.png`（真实窗口，演示盘 `U:\`，不含本机路径）。

验收（用户 2026-11-26 定：这次只加主题和列表项，效果一致即可，不再跑多轮；全量交给 CI）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性 | 读 diff；查所有列出主题名的地方 | 5 处列表都有 `whale`；`ut` 里另 3 个文件的名单都从 `BUILT_IN` 推出，不用改。docs-check 4/4；`unifyterm-config` 43/43、`ut` 117/117、`art` 2/2；clippy、fmt 干净 |
| 2 | 机制通路 | release 版真实窗口取色；`ut prompt` 看转义 | 文字区 `#0b1530`、侧栏 `#0f1b3a`，与主题文件一致；侧栏图片区不是侧栏色的像素：有图 5760、`picture = ""` 时 0；背景图：文字区 3826 种颜色（关掉时 1 种）；`ut prompt` 第一段底色 `48;2;77;107;254`，有圆分隔符 |
| 3 | 机制通路（新 6 套） | 每套开两次真实窗口：主题自带背景图，和设置里 `wallpaper = ""` | 6/6 通过：侧栏色、文字区底色都和主题文件一致；侧栏图片区 5760 个像素不是侧栏色；文字区颜色数：带背景图 988–6827，关掉 1 |
| 4 | 换图后 | 17 套的单元测试；release 版 8 套各拍一张真实窗口（演示盘） | 配置 43/43，`ut` 117/117，`art` 2/2，clippy、fmt、docs-check、许可证清单干净；8 张截图各是对应主题：背景图、侧栏角色、`ut theme` 列出 17 套、`*` 标在该主题上 |

第 2 轮两项失败，都是检查脚本的错，代码没改：

- 侧栏取色点 (1100,300) 落在 codex 卡片的文字上（读到 `#54648b`）。换空白处 (1100,450)，读到 `#0f1b3a`。
- 背景图"没画出来"：脚本把第一张截图存成了设置文件旁的 `whale.png`。按规则旁边的同名文件优先于自带的图，那张截图的文字区是纯底色，叠上去看不出。同一个 exe 在干净目录里重拍，背景图正常（3826 种颜色）；`aurora.png` 在原目录也正常（1580 种）。

遗留：macOS、Linux 上没有看过这些主题的画面。`clay`、`lyre` 的人物在图里偏小，侧栏图片区里更小（用户看过预览，没要求改）。`prism` 的名字是按三棱镜起的，定稿的图是狐耳捧书，没有三棱镜。

## 2026-11-26 · 0.7.0：主题配置的提示符（M12）

用户："光标左侧那一行的配置，可以借鉴 p10k，我们也允许在主题中配置"；看过 `demo/prompt.html` 后加了渐变、最新提示符上从左到右的光效（只划过有字的格）、光效间隔可配；"ut setting 和配置文件里新增这一块"；"先写好数据结构，再实现功能"。计划和实现时改动的决定见 `docs/plan-m12.md`。

做了什么：

- 数据结构（`crates/config/src/prompt.rs`）：`PromptConfig`（一层的 `[prompt]`，除 `enabled` 都可省略）、三层合并（设置 > 主题 > 默认）后的 `Prompt`、`Segment`、`Paint`（主题 16 色按名字或 `#rrggbb`）、`Palette`（提示符用的颜色，bar 色和窗口同一算法）。主题不能打开 `enabled`。`ut setting` 多 17 项、两种值的类型（段、颜色）和可选列表。
- `ut prompt`：收集事实（目录、git 分支、0.3 秒内的改动、Python 环境、耗时、退出码），生成每格带 24 位颜色的 `Rendered`（lean、classic、rainbow、plain；一行或两行；渐变），再按 shell 转义。`ut prompt preview`。九套内置主题各有一个 `[prompt]`。
- 钩子：`prompt.enabled` 时新 tab 得到 `UNIFYTERM_PROMPT`（`ut` 的路径），PowerShell、bash、zsh、fish 的钩子每个提示符调用它。
- 窗口：自己画 powerline 的 16 个分隔符（`powerline.rs`，多边形）；光效（`shine.rs`：`PromptSpan`、`Sweep`、`glow_at`），只在 shell 停在提示符时扫，只照亮有字或有底色的格，空白超过 2 格的压成 2 格。
- `verify.ps1` 新增 `prompt` 一节（4 项）。

定性（过程中发现的问题）：

| 问题 | 定性 | 修法 |
|---|---|---|
| fish 钩子 `preexec` 一行在每条命令的输出前印出 `e]133;C\`（从 fish 钩子写成起就有）；新提示符行印出 `%s` | 共性（fish 单引号里 `\\` 是一个反斜杠，放在格式中间就吃掉后一个字符）；边界遗漏 | 全文件查 `printf`：只有这两处在格式中间；每个标记单独 printf。WSL 里 fish 实测：错标记 0 次 |
| `loop` 光效在命令运行时仍扫最新提示符的位置：全屏程序里那是程序的字，历史满了之后标记的行号会移动 | 结构缺陷（光效该以"shell 停在提示符"为前提） | `Session::at_prompt`（有输入标记、没有命令、不是全屏）控制光效；新测试 |
| `git status` 输出超过管道容量（3000 个未跟踪文件，135 044 字符）时，git 等着写，直到 0.3 秒上限被停：每个提示符 344–369 ms、改动丢失 | 边界遗漏 | git 运行时在另一线程读输出：89–95 ms，显示 `?3000` |
| 目录名、分支名里的控制字符（换行）会打乱提示符的行 | 边界遗漏 | 显示成 `?`；新测试 |
| 两边都没有段时两行提示符留一个空行 | 边界遗漏 | 空的第一行不打印；新测试 |
| bash 用户开了 `set -u` 时 `PS0` 每条命令报错 | 边界遗漏 | 读开始时间带默认值 |
| `ut --help` 没列 `ut prompt`；`ut theme --help` 和 README 没写主题的 `[prompt]` | 文档遗漏 | 补上 |

会不会引入新问题：`prompt.enabled` 默认关，关着时钩子不调 `ut`（PowerShell 钩子里自己的提示符仍只调用一次）；窗口里光效默认 `off`，`Sweep` 为空时每帧不多做事；`config::theme` 多返回一个值，三处调用都改了；`Snapshot` 多一个字段，只有一处构造。

各 shell 实测：PowerShell、bash（Git Bash）在 UnifyTerm 窗口里；zsh、fish 在 WSL Ubuntu 26.04 的伪终端里（一行时右侧进 zsh 的 `RPROMPT`、fish 的右提示符；两行时在第一行末尾）。

轮次：

| 轮 | 视角 | 测试 | 结果 |
|---|---|---|---|
| 1 | 静态一致性（review + 全量 `round.ps1`） | 398 测试通过；实机 178 通过 4 失败（`ai` 一节） | review 发现两处（光效在命令运行时扫；主题帮助缺 `[prompt]`）：不计数 |
| 2 | 机制通路存活（全量 `round.ps1` + 反证） | 399 测试；实机 179 通过 3 失败（`ai` 一节）；`shine = "off"` 时最新提示符相邻两帧变化 0 像素、`loop` 989；`ut setting set prompt.style rainbow` 后下一个提示符的圆分隔符 0→1 | 计数（1） |
| 3 | 代码正确性（错误路径、资源） | — | 发现 git 管道、控制字符、空行三处：不计数，重新计 |
| 4 | 逻辑和不变量（全量 `round.ps1`） | 401 测试；实机 181 通过 1 失败（`ai` 一节）；Linux、文档、网页通过 | 计数（1） |
| 5 | 可复现性 | 48 种主题×样式×渐变、3 个 shell 各 3 次：每个 shell 3 次的字节哈希相同、3 个 shell 互不相同；401 测试；`prompt` `themes` `settings` 三节各跑两次 | 计数（2） |
| 6 | 边界输入（实机） | 窄窗口（47 列）右侧在目录那一行、不折行；主题的 `[prompt]` 写错（`lines = 7`）：窗口提示 `prompt.lines is 7: it must be 1 or 2`，提示符退回 `> `，shell 照常；8 个渐变色、`shine_every = 600`；两边都没有段时只有 `❯` | 计数（3） |

不是代码的问题、照常计数的失败（依据和推断）：

- `ai` 一节（模型相关）第 1、2、4 轮各有 1–4 项失败，失败的项每次不同（"同意后显示建议"几乎每次都在）。依据：今天用已发布的 0.6.2 跑同一节两次，同样在"同意后显示建议"等项失败（2 项、1 项）；同一场景单独跑，新版 6/6、0.6.2 4/4 通过；把 PowerShell 钩子换回 0.6.2 的版本，整节也失败（1 项、3 项）。推断：机器忙时 shell 的回显有停顿，模型的同意框在准备行中间弹出，准备行末尾的 Enter 被当作"同意"。没有查清的是同一节里哪一项留下了影响后一项的东西。
- 第 5 轮 `themes` 一节第二、三次失败 1 项："读屏幕的探测窗口是 `#00008d` 而不是 `#0000ff`"：这是检查自己的前提检查，探测窗口不是 UnifyTerm 的，屏幕上有东西变暗或盖住了；第一次 27 项全过。
- 第 5 轮"3 个 shell 只有 2 种输出"：PowerShell 截获程序输出时丢掉了 `\x01 \x02`，改成按字节写文件比较后是 3 种。
- 第 6 轮第一次的 3 项失败都是检查脚本写错（回放宽度猜成 40 列而 shell 是 47 列；`cls` 清掉了窗口的提示；复制的主题已有 `[prompt]` 又加了一个；匹配要求 `❯` 后有空格而回放去掉了行尾空格）；改脚本后只重跑这几项，全过。

发版：

| 项目 | 结果 |
|---|---|
| CI（`72bbdfa`） | Windows、macOS、Ubuntu 通过 |
| 标签 `v0.7.0`，release 工作流 | 通过；Release 18 个文件，不是草稿；清单提交 `9430d22` |
| Homebrew tap、Scoop bucket | 两个工作流通过；formula 3 个哈希、bucket 1 个哈希都是 Release 的；都写 v0.7.0 |
| 网页 | 显示 0.7.0、401、182 |

遗留：transient 提示符、cmd.exe 的提示符、Nerd Font 图标没做；git 状态约 90 ms，超出计划的 80 ms（可按 `.git/index` 修改时间缓存）；macOS 上的窗口画面没人看过（CI 构建和测试）；同意框在打字中途弹出时会接住本是给 shell 的 Enter：这是 0.3.0 起就有的行为，值得另做（例如框刚出现的片刻不接 Enter）。

## 2026-11-26 · 第二支宣传视频（0.3.0 到 0.6.2），发到 B 站和 YouTube；窗口形状预览页

用户：主题做好了，再做一版视频，讲之前到现在加的功能，B 站中文、YouTube 英文；文案在 ego lite 里让 ChatGPT 网页版按仓库生成；之后做一个本地 HTML，看任意半径圆角和椭圆窗口的样子。

- 文案：给 ChatGPT 仓库地址、11 个定好画面的场景和写法要求（平实、不用比喻和口号、只写 README 有的）。它给了字幕、中英文旁白、两个平台的标题简介标签。核对后改了 4 处：YouTube 标题 82 字符超过 70，缩短；标签里 "Developer Tools" 重复，拆成 10 个；tabbar 的英文旁白补上 "move the pointer"；两句字幕加上按键名。
- 录屏：`tools/promo.ps1 -Cut second`（原来的视频是 `-Cut first`，默认不变）；`-Only` 只录指定场景。新场景各用一套主题（aurora 带背景图、eclipse、day、phosphor、night、paper-dark）。设置文件放在演示盘上，`ut theme`、`ut setting` 打印的路径只有 `U:\`。`tools/fake-model.ps1` 加 `-Asked FILE`：给一句话指定命令和说明；不传时行为不变。
- 录制中发现并修掉的：场景名 `keys` 和 PowerShell 哈希表的 `.Keys` 冲突，旁白循环把那一段的文字当成键名（改名 `shortcuts`）；`sources`、`fix`、`tabbar` 三段停在不对的画面上（退出后的空提示符、回车之后、收起之后），改成停在列表、改正框和标签栏回来的画面上；edge-tts 一次给了残缺的 mp3，加了读不出时长就重问、最多 3 次。
- 结果：103.6 秒；11 段旁白起点两种语言相同（0.3、7.6、17.1、27.6、36.7、47.0、58.0、67.1、77.3、87.1、95.0 秒）；最响处 -6.9 dB（中）、-5.7 dB（英）。逐张看过画面：提示符只有 `U:/`，没有本机路径和 PowerShell 的历史预测。
- 检查：`scripts-check` 0 失败；`verify.ps1 -Section ai`（用到 fake-model 的那一段）0 失败。
- 发布：YouTube 公开 https://youtu.be/3fT1yBMCyZM （oEmbed 读到标题）；B 站 BV11RyCz8ENd，分区科技数码（tid 231，和第一支相同），封面是片头卡片，投稿后状态"开放浏览"。
- 窗口形状预览页 `demo/window-shape.html`：圆角矩形（半径任意）、胶囊、椭圆、圆；字铺满后切掉角上的格，或缩到形状里面；阴影跟着形状、系统的矩形阴影、没有。按当前大小数出完整、切掉一部分和看不见的格。860×499 的窗口：半径 120 时完整的少 1%，胶囊 9%，椭圆 17%；圆缩到里面比方角少 54%。无头 Edge 在 1440 宽下截图看过 6 种状态；手机宽度没有测成（无头窗口最窄约 500 像素）。

## 2026-11-25 · 0.6.2：只算了一部分的花费带 `+`

keepane 一侧的建议：`cost_partial` 为 true 时，cost 只是有价格的那部分 token 的花费，真实花费更高。keepane 自己显示成 `$2.10+`（`Stats::cost_text`，已核对它的代码）。侧栏原来不读这个字段，显示 `$2.10`。

改法：`Agent` 读 `cost_partial`（`null` 和没给都当 false）；卡片上花费后面加 `+`。花费不知道时没有花费，也就没有 `+`，和 keepane 一样。

定性：边界遗漏，只此一处。别的读 keepane 数据的地方没有花费。

会不会引入新问题：`cost_partial` 为 false、没给、`null` 时卡片文字和 0.6.1 相同（单元测试逐字断言）。字段类型不对（`"yes"`）时那一条读不了，按 0.6.1 的逐条规则处理，其余卡片照常。

验收轮（按用户的话只测改动影响的范围）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 机制通路存活 | `cargo test -p unifyterm agents::`；clippy（`unifyterm`） | 8 通过（新加 1 个；第 9 个只在 Unix 上跑）；clippy 0 |
| 2 | 实机看样子；静态一致性 | 窗口里两张 `cost_partial: true` 的卡片截图；`docs-check`、`site-check`、`notices -Check` | 截图显示 `$3.25+`、`$0.00+`；三项检查 0 失败 |
| 3 | 原行为不变 | 实机检查 agents 一段；`unifyterm` 全部单元测试 | 16 通过；141 通过 0 失败 |

没跑的：实机检查的其余 9 段、其余 crate 的测试、Linux 上的 `ut`。交给 CI。

发版（2026-11-25）：CI（`3e42d9d`）三个平台通过；标签 `v0.6.2`，Release 18 个文件；包清单由工作流提交 `1a78673`；formula 3 个下载地址都是 v0.6.2、3 个哈希与 Release 相同；Scoop bucket 0.6.2、哈希相同；网页显示 0.6.2、356、178。

## 2026-11-25 · 0.6.1：别的程序写的 JSON 里的 `null`

现象（keepane 一侧报告，用户转来）：keepane 的窗格里运行一个 keepane 没有价格表的 agent 时，侧栏的卡片全部消失，只剩一行 "keepane's answer could not be read: see the log."。

核实：

- 用户机器的日志里有 48 行 `invalid type: null, expected f64 at line 1 column 451..453`。
- keepane 的 `list-agents -J` 对不知道的花费给 `"cost": null`（它的代码注释和测试都写明）。这边 `Agent.cost` 是 `f64`。`#[serde(default)]` 只管字段没给，不管字段给了 `null`。
- 列表是整体解析的：一条读不了，全部读不了。

定性：

| 问题 | 结论 |
|---|---|
| 个性还是共性 | 共性。"字段要么是它的类型，要么没给"这个假设，在读别的程序写的 JSON 的三处都有：agents 列表（`agents.rs`，9 个字段）、命令清单（`programs/read.rs`，29 个字段）、模型的回答（`assist/lib.rs`，8 个字段）。别处没有：更新检查读成 `Value` 再取字段；`ut mcp` 同样；自己的状态文件读不了就重写；设置和主题是 TOML，没有 `null` |
| 结构缺陷还是边界遗漏 | 两层。边界遗漏：`null` 是"没给"之外的第三种情况，三处都漏了。结构缺陷（只在 agents）：一条的错让整个列表作废 |

改法：

- 一个共用的读法 `unifyterm_programs::or_empty`：`null` 读成这个字段的空值。三处的每个非 `Option` 字段都用它。类型不对的值仍然报错，命令清单的报错仍然带行号。
- agents：`cost` 改成 `Option<f64>`，不知道就不显示（没给也一样，原来显示 `$0.00`）。列表逐条读：读不了的那条记下第几条和原因，其余照常显示；卡片上方多一行 "1 of keepane's 4 agents could not be read: see the log."，日志每分钟最多一行，写前 3 条的原因。
- 模型的回答：`"command": null` 现在等于空命令（"模型没有命令"），原来是一条报错。纠正的弹框在 `reason` 为空时不留空行。字段没给仍然是错（没有改）。
- 实机检查加 1 项（177 → 178）；单元测试加 5 个（350 → 355）。

会不会引入新问题（逐项查过）：

| 担心的 | 查的结果 |
|---|---|
| 原来读得了的命令清单，读出来变了 | 5 份真实的清单（git、curl、ffmpeg、dotnet、keepane），0.6.0 的 `ut` 和新的 `ut` 各做 check、add、列表、show：输出逐字节相同，存下的文件哈希相同 |
| 原来的 agents 列表显示变了 | 夹具的两张卡片文字不变（单元测试断言原文）；实机检查原有的 15 项仍通过。变的只有一处：花费字段没给时不再显示 `$0.00` |
| 类型不对的值被悄悄接受 | 没有：`"hidden": "yes"` 仍报 `expected a boolean at line 2 column 14`；列表里的 `null`（`"aliases": [null]`）仍拒绝 |
| 模型回答里原来拒绝的，现在被采用 | 没有：`completion` 为 `null` 仍不给建议；`parts` 为 `null` 仍报错；字段没给仍报错 |
| 新增的状态 | 没有新增可变状态。`unread` 随每次读到的列表一起换掉 |

验收轮：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 机制通路存活；原行为不变 | 三个 crate 的单元测试；实机检查 agents 一段，新程序和已安装的 0.6.0 各跑一遍；命令清单探测 24 项（0.6.0 对新版） | 单元测试 140 + 24 + 38，0 失败。实机：新程序 16 项通过；0.6.0 上新加的那项失败（0 张卡片，应为 3），其余 15 项通过，说明这项检查抓得到这个问题。探测 24 项通过：5 份清单 4 种输出都相同；每份清单把没给的字段写成 `null`（1106 到 13252 个）后新版读出的命令相同，0.6.0 全部拒绝 |
| 2 | 静态一致性；边界；可复现性 | 全工作区 fmt、clippy、测试；文档、网页、脚本检查；数三处读法里没有保护的字段；三个 crate 的测试连跑 3 遍 | fmt 0，clippy 0 警告，测试 355 通过 0 失败；`docs-check`、`site-check`、`scripts-check` 各 0 失败；46 个字段里既没用 `or_empty` 也不是 `Option` 的：0；3 遍结果相同 |
| 3 | 发布的那个构建（release）| fmt、clippy、release 构建、全工作区测试、99 个命令的 `--help`；实机检查受影响的三段（agents、programs、ai）；命令清单探测 24 项；`site-check` | fmt 0，clippy 0，测试 355 通过 0 失败，99 个命令都启动。实机：agents 16 通过，ai 27 通过，programs 12 项里 11 通过、1 失败（见下）。探测 24 通过。`site-check` 0 失败。**计数**：失败不是代码的问题 |

按用户当天的话（"改动小只测对应的测试用例就行"），第 3 轮没有跑全量：实机检查 178 项里跑了 55 项（三段），其余 7 段没跑；Linux 上的 `ut` 没跑。全量由 CI 在三个系统上跑。开头跑了一半的全量（到第 3 步为止）被停掉，上面第 3 轮的前五个数字取自它。

第 3 轮那 1 项失败（`auto: a command the description has is run`）为什么不是代码的问题：

- 读数：屏幕最后一行是空的提示符，整个屏幕上没有 `git status --short`。
- 这指向什么：那行 `# git status in short form` 被 shell 当注释执行了，窗口没有把它当成一句话交给模型。窗口只在知道输入行内容时才接管回车；shell 还没画出提示符时回车直接进了 shell。这是 shell 启动比检查工具等的 4 秒慢时会出现的情况。
- 依据：同一个 release 程序、代码没动，这一段重跑 3 次，12 项都通过；已安装的 0.6.0 跑 1 次也通过。这次改动的代码（读 JSON 的字段）不在"回车算不算一句话"这条路上。
- 推断的部分：shell 启动慢是从读数推出来的，那次运行的原始记录已随临时目录删掉，没有直接看到。模型那次有没有被问到也没有记下。
- 加固：这项检查现在在结果里写出"屏幕上命令出现几次、这次运行模型被问了几次"，下次失败时能直接分清是窗口没接管，还是模型答得慢。检查工具本身"等 4 秒就开始打字"没有改。

网页上的测试数我先写成了 356，量出来是 355（新加的测试是 5 个），已改。这是提前写的数字错了，不是代码。

没有实机验证的：模型回答里的 `null` 只有单元测试。窗口里对"空命令"和"报错"的区别是弹框里的一句话，实机检查读不到弹框的字。

顺带看到、没有改的：keepane 在花费只算出一部分时给 `cost_partial: true`，它自己显示成 `$2.10+`。侧栏不读这个字段，显示 `$2.10`。

发版（2026-11-25）：

| 步骤 | 结果 |
|---|---|
| CI，提交 `fa60508` | Windows、macOS、Ubuntu 三个平台通过 |
| 网页发布 | 通过；线上显示 0.6.1、355、178 |
| 标签 `v0.6.1`，`release.yml` | 4 个构建任务通过；Release 18 个文件 |
| 包清单 | 工作流自己提交 `acad351` |
| Homebrew formula | 3 个下载地址都是 v0.6.1，3 个哈希都与 Release 的相同 |
| Scoop bucket | 版本 0.6.1，哈希与 Release 的相同 |

## 2026-11-25 · 0.6.0（M11）：按键可配置、paper 主题、背景图、macOS 上的两处

设计和在 Mac 上查出的问题见 `docs/plan-m11.md`。

做了什么：

- `[keys]`：10 个动作各一项，值是键的列表。写法宽松读入、统一保存（`ctrl-alt-cmd-shift` 的顺序）；会被 shell 用到的键和重复的键拒绝；改了窗口立即重新绑定。"解释"（Ctrl-Shift-E）改成和别的窗口键同一种机制。
- 主题 `paper-dark`、`paper`：keepane 的颜色。主题省掉光标色或选区色时，从主题自己的颜色算。
- `theme.wallpaper`、`theme.wallpaper_opacity`：图垫在整个窗口最下面，按比例放大到盖住窗口。
- macOS：全屏时标签栏左边不再留 76 像素；标签栏在窗口模式下也能收起（系统的三个按钮一起藏）。
- `UNIFYTERM_LOG=info`：日志多记一级。
- 设置项 49 → 61。主题 7 → 9 套。

验收前查出并改掉的：

| 现象 | 怎么查出的 | 定性 | 改法 | 会不会引入新问题 |
|---|---|---|---|---|
| macOS 上默认设置被判无效：4 个测试失败，窗口带一行"设置没有采用" | 在用户的 Mac 上编译、跑测试 | 个性：macOS 的默认键 `cmd-shift-a` 与统一写法的顺序（当时 `ctrl-alt-shift-cmd`）不一致。结构：另一个系统的默认值，在本系统上没有测试读过 | 顺序改成 `ctrl-alt-cmd-shift`（GPUI 自己的写法）；加一条每个系统都读两张默认表的测试 | Windows 和 Linux 的默认键里没有同时带 cmd 和 shift 的，不受影响。0.5.0 没有 `[keys]`，没有已存的旧写法 |
| 标签栏"显示 1.5 秒后收起"不收 | 同上：Mac 上日志里没有"藏按钮"那行 | 个性。边界遗漏（0.5.0 就有）：判断"鼠标在标签栏上"只看 y 不超过下沿，鼠标在窗口上方外面时 y 是负数，也算在 | 鼠标要在窗口范围内才算；判断抽成纯函数，测 6 个窗口外的位置 | Windows 上"自动收起"的 2 项实机检查改后仍通过 |
| macOS 的 clippy：一个 `unsafe` 块里 4 个操作 | 同上 | 本机代码没碰到过这条规则 | 每个调用一个块 | — |
| 主题文件省掉 `cursor`、`selection` 时用了 Tokyo Night 的值 | 加 paper 主题时读代码看出 | 个性。边界遗漏 | 主题自己的前景色；背景往前景走五分之一 | 内置九套都自己给了这两个颜色 |
| 一条测试只在 Windows 上成立（用了只有 Windows 默认表里有的键） | Mac 上测试失败 | 测试的问题 | 换成两张表都有的键 | — |
| 实机检查里 Ctrl-Alt 组合键不起作用 | 新加的检查失败 | 检查工具的问题：GPUI 分别读左、右 Alt 键的状态，工具只标了总的 Alt | 工具同时标上左 Alt | — |

验收轮（"不是代码的问题不重新计数"是用户当天定的规则，已写进全局 `CLAUDE.md`）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 全量 + 静态一致性 | `tools/round.ps1 -Profile release`。README 对代码：设置 61 = 61，按键 28 = 28，环境变量 6 = 6 | 17 项里 16 项通过。实机检查 175 通过、2 失败：两项读真实屏幕的（见下）。单元测试 350；Linux 上 `ut` 100。**计数**：失败不是代码的问题 |
| 2 | 边界和退化输入 | 36 项走 `ut`：13 种键的写法各存成什么、14 种被拒绝的键且文件不变、手写成别的写法、不存在的动作、10 个动作都去掉键再恢复、两个动作换键、九套主题、省掉光标色的主题。12 项在 release 窗口里：墙纸是随机字节、0 字节、不存在、不是图片的文件；墙纸 1×1、3000×10、10×3000；`wallpaper_opacity = 0`；在标签页里设上再去掉墙纸；墙纸加透明、毛玻璃、收起、侧栏、全屏；所有动作都没有键时窗口仍能打字；一个键换给另一个动作 | 48 项通过。发现 1 处：很小的图当墙纸时四周渐隐（见下），不改代码，写进 README 的已知限制 |
| 3 | 可复现性 | 全量再跑一遍 | 17 项通过，0 失败。实机检查 177（读屏幕的三项第 1 次读数有效）；单元测试 350；Linux 上 `ut` 100 |

第 1 轮那 2 项失败为什么不是代码的问题：

- 读数：不透明度 1 的蓝窗口从屏幕读出 `#00008d`（应为 `#0000ff`），0.5 的读出 `#470046`（应为 `#80007f`）；窗口圆角三种情况都没读到窗口自己的蓝色。
- 依据：两个颜色都是应有值的 0.55 倍。不透明的窗口不可能自己变暗；同一比例变暗只能是屏幕上盖着一层半透明的暗色。这一节单独重跑（同一个 release 程序，代码没动）27 项全过；第 3 轮全量也过。
- 推断的部分：盖在屏幕上的是什么（猜是截图工具的选区遮罩）没有查实。
- 加固：读屏幕的三项现在先读一个不透明的蓝窗口作校准，量完再读一次；两次都是 `#0000ff` 读数才算数，否则 20 秒后重来，最多 3 次；3 次都不对就报失败并说明屏幕被盖住。

第 2 轮的发现：墙纸在窗口露出图片边缘的地方会往背景色渐隐，宽度约为图片的半个像素。400×200 的图放大 3.1 倍：左右（被裁掉的方向）逐像素准确，底边 2 行渐隐。1×1 的图则整个窗口都是渐变。这是显卡放大图片时的插值。探测脚本里"1×1 的图铺成纯色"是我设错的期望，改成读图的中心后通过。

在用户的 Mac 上（macOS 27.0.1，arm64；用 `-F gpui/runtime_shaders`，那台机器没有 Xcode 的 `metal`）：

| 检查 | 结果 |
|---|---|
| clippy（`unifyterm`、`unifyterm-config`、`ut`，`-D warnings`） | 0 个问题 |
| 测试 | `unifyterm` 137 通过，`unifyterm-config` 33 通过 |
| 窗口，`window.tab_bar = "auto-hide"`，窗口模式 | 8 秒后还在；设置被采用；日志："asked to be Hidden; hidden now: 3 of 3" |
| 窗口，`"always"` | 8 秒后还在；没有动三个按钮 |

发版（2026-11-25）：

| 步骤 | 结果 |
|---|---|
| CI，提交 `3374c2e` | Windows、macOS、Ubuntu 三个平台通过（macOS 这次第一遍就分到了运行机器） |
| 网页发布 | 通过 |
| 标签 `v0.6.0`，`release.yml` | 4 个构建任务通过；Release 18 个文件 |
| 包清单 | 工作流自己提交 `cb5a427` |
| Scoop bucket | 0.6.0；哈希与 Release 的 zip 相同 |
| Homebrew formula | 0.6.0；3 个哈希都是 Release 里的 |
| 网页 | 线上显示 0.6.0、350、177、61 个设置项 |

用户的 Mac 上的收尾：临时文件（仓库副本、构建目录 8.9 GB、数据目录）已删；这次开的窗格和 11 月 23 日留下的 `ut-repeat`、`ut-repeat-2` 都已关闭。会话 `DFINE` 关空后在 Mac 上留成"已保存"，删它的命令被权限判定拦住，已请用户在 Mac 上运行 `keepane delete-saved DFINE`。

没验证的：

- macOS 全屏时左边不再留空：没法在那台 Mac 上模拟全屏按键，只有代码和 CI。
- macOS 上三个按钮藏起来后的样子、标签栏出现时它们的位置：取不到画面，要用户看。
- 背景图、paper 主题在 macOS 和 Linux 上的样子。

## 2026-11-25 · 0.5.0（M10）：主题和外观

设计、实现时改动的决定、用户看过第一版后加的东西、以后可加的字段，都在 `docs/plan-m10.md`。

做了什么：

- 主题：七套（`tokyo-night` 和用户的六套，文件在 `demo/themes/`，编进程序）。`theme.name` 选主题；自己的主题是设置文件旁 `themes/NAME.toml`。窗口跟着设置文件和正在用的主题文件变。
- `[theme]` 的键从 5 个到 18 个：加了 7 个界面色（`bar`、`panel`、`well`、`rule`、`edge`、`muted`、`symbol`）、`opacity`、`blur`、`picture`、`rounding`、`corners`、`name`。主题文件能给除 `name` 外的全部；设置文件里的同名项盖过主题的。
- 主题文件里这个版本不认识的键和表：跳过，`ut theme check` 点名。
- `ut theme`：列出、`NAME`（先读主题，读不了就不写）、`show`、`new [--from]`、`check`、`directory`。`ut setting` 里 `theme.name` 是可选列表。
- 窗口按预览页 `demo/appearance.html` 重画：标签栏（高 46）、标签、命令列表（多一行标题）、弹框、Agents 侧栏（宽 268，有标题行和关闭按钮）、侧栏底部的主题图。
- `window.tab_bar = "auto-hide"` 和 Ctrl-Shift-B。
- 浅色主题下，白字落在主题背景上、对比度低于 2 时，改用主题的文字色。
- 设置项 35 → 49。

验收前查出并改掉的（都在进入验收轮之前；前 4 条是产品的问题，后面是检查脚本的问题）：

| 现象 | 定性 | 改法 | 会不会引入新问题 |
|---|---|---|---|
| `ut setting set window.opacity 0.1` 被拒绝（单元测试查出） | 个性：只有"数字"类设置的范围检查按 f64 比较，而设置按 f32 保存。边界遗漏：以前的上下限 6、72、1、2、0、64 在两种精度里是同一个数，0.1 不是 | 按 f32 比较 | 以前的上下限在 f32 里也精确，结果不变。测试：`0.1`、`1` 被接受，`0`、`0.0999` 被拒绝 |
| 侧栏的图画到了侧栏左边的文字区上（用户看到的） | 个性：只有这一处用"铺满并裁掉"。边界遗漏：GPUI 的图片元素按比例铺满后不自己裁 | 外层加 `overflow_hidden` | 只影响这一个元素。实机检查：侧栏旁边 24150 个像素全是文字背景色 |
| 命令列表的右边被侧栏截掉（截图看出） | 个性。边界遗漏：新加的左右留白让列表比原来宽 24 像素，超出最后一列 | 列表超出最后一列时往左移；比整个文字区还宽时收窄 | 不超出时位置不变 |
| 当前标签下的短线只画出 1 像素高（读像素看出） | 个性。边界遗漏：照预览页放在标签底边外 1 像素处，被标签自己的边线盖住一半 | 放在底边内 | 实机检查：短线的颜色有 56 个像素（30×2 减去圆角） |
| 实机检查 7 项失败 | 检查脚本里的坐标是旧布局的（文字行下移 12 像素、侧栏从 300 变 268） | 改坐标 | — |
| 实机检查里卡片计数为 0 | 我改脚本时一个数组字面量里用了 `+`，一行赋值丢了 | 补回 | — |

验收轮：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性 + 全量 | `tools/round.ps1 -Profile release`。另：全仓搜 `window.opacity` 等已删的名字 0 处；README 的设置表对代码 49 = 49，按键 28 = 28 | 17 项通过，0 失败。单元测试 341；实机检查 171（跑到结尾，没有缺的节）；Linux 上 `ut` 100；历史搜索 p95 1.56 ms |
| 2 | 边界和退化输入 | 49 项探测走 `ut theme check`、`ut theme NAME`、`ut setting set`：空文件、只有注释、带 BOM、CRLF、没有末尾换行、2.5 万行、重复的键、透明度和圆角的上下界各两侧、类型写错、表里套表、图片不存在或是文件夹、名字 64 和 65 个字母、5 种非法名字、连续选 10 个主题。7 项在 release 窗口里：图片文件是 4096 个随机字节、是 0 字节；窗口缩到 420×260；1.5 秒里换 6 套主题；透明 0.1 + 毛玻璃 + 方角 + 圆角 18 + 自动收起 + 进出全屏 + 开关标签；开窗口时主题不存在；主题文件开着窗口时写坏再写好 | 56 项通过，0 失败 |
| 3 | 可复现性 | `tools/round.ps1 -Profile release` 再跑一遍，与第 1 轮逐项比对 | 17 项通过，0 失败。单元测试 341；实机检查 171，与第 1 轮逐项比对（名字和结果）0 处不同；Linux 上 `ut` 100；历史搜索 p95 1.67 ms |

第 2 轮里我的探测脚本自己错了一处期望（主题文件夹里有脚本故意放的坏主题，所以列表的退出码是 1），改了期望重跑全部 49 项。产品没有问题。

在真实屏幕上量的（不是窗口自己的截图；Windows 11）：

| 量什么 | 怎么量 | 结果 |
|---|---|---|
| 透明度 | 红色背景的窗口后垫，蓝色背景的窗口盖在上面，读屏幕上两者重叠处的一个像素 | 不透明度 1：`#0000ff`；0.5：`#80007f`；0.25：`#bf0040` |
| 毛玻璃 | 后面垫红白条纹，上面盖不透明度 0.5 的蓝窗口，读屏幕上一行 300 个像素里有几种颜色 | 不开：2 种（`#80007f`、`#8080ff`）；开：24 种 |
| 窗口圆角 | 后面垫大一圈的红窗口，从上面窗口外形的角沿对角线数，到它自己的蓝色之前有几个像素 | `square` 1（系统的边线）、`small` 2、`round` 3 |
| 侧栏的图只在侧栏里 | 窗口自己的截图：侧栏底部 16120 个像素里不是侧栏底色的；旁边文字区 24150 个像素里不是文字背景色的 | 16120；0 |

六套主题的界面色对预览页（窗口截图里读像素，每套 4 项）：标签栏底色、当前标签底色、文字背景、当前标签下短线的颜色，24 项全部相同。`night` 和 `day` 在预览页里是 oklch 写的，换算成十六进制后比对；换算用 `screen` 一项和主题文件的 `background` 对过（两套都相同）。

发版（2026-11-25）：

| 步骤 | 结果 |
|---|---|
| CI，提交 `b4e539d` | Windows、Ubuntu 通过。macOS 第一次等了 15 分钟没分到运行机器，被取消（0 步，"not acquired by Runner"）；重跑后 6 分钟通过 |
| 网页发布 | 第一次就通过（`build`、`deploy` 两个 job；上一版改的工作流） |
| 标签 `v0.5.0`，`release.yml` | 4 个构建任务通过；Release 18 个文件 |
| 包清单 | 工作流自己提交 `d5b6cbe` |
| Scoop bucket | 0.5.0；哈希与 Release 的 zip 相同 |
| Homebrew formula | 0.5.0；3 个哈希都是 Release 里的 |
| 网页 | 线上显示 0.5.0、341、171、49 个设置项 |

遗留：

- macOS 和 Linux：新界面、透明度、毛玻璃没人看过，只有 CI 的编译和单元测试。macOS 上红绿灯按钮的位置按 46 像素高的标签栏重新算了（y 从 11 改到 17），没在真机上看。
- 有一次实机检查里"默认主题的侧栏底部全是侧栏底色"失败（16120 个像素都不是），紧接着重跑通过，之后的三次全量运行也通过。当时用户正在用这台机器，测试窗口会抢焦点。没有找到别的原因；判断是外部干扰，这是我的推断，不是查实的结论。
- 预览页里有、窗口没做的：右上角三个按钮、底部状态栏、`phosphor` 的下划线光标、`riso` 的硬投影、`eclipse` 的渐变短线、卡片上的"运行中 / 等待输入"（keepane 的数据里没有）。
- 侧栏的图只在设置或主题文件变了之后重读；只改图片文件本身不会。
- 任意半径的窗口圆角：用户定在这一版之后做。

## 2026-11-24 · M9：命令清单协议（0.4.0）

设计和实现时改动的决定见 `docs/plan-m9.md`。

做了什么：

- 新 crate `unifyterm-programs`：读 OpenCLI 0.1 的清单；逐词走清单；补全、核对、解释、给模型的文字；数据目录下 `programs/` 的存放和重读。只依赖 serde。
- `ut program`：`add`、`check`、`show`、`remove`、`directory`，不带参数时列出。
- 窗口：输入行下面的列表在历史的行后面加清单的词（最多 6 行）；命令失败后用清单纠正；Ctrl-Shift-E 对有清单的简单命令不问模型直接解释；`#` 一句话时把清单的文字交给模型，并用清单核对回答，核对不过的不自动运行。
- `distance`（两个名字差几次按键）从 assist 搬到新 crate，两处共用。
- 没有新的设置项（仍是 35 个）。

开发中用真实清单查出并改掉的（都在进入验收轮之前）：

| 现象 | 原因 | 改法 |
|---|---|---|
| curl 的解释一行有几百个字符 | 解释里用了说明全文 | 只用第一句，最长 110 字符 |
| `dotnet biuld` 不被纠正 | 根命令既有子命令又有参数，词被当成参数 | 还没给过参数时，离子命令 1 到 2 次按键的词报出来 |
| `--prot 80` 之后的 `80` 会被报成"没有的子命令" | 不认识的选项后面的词按普通词处理 | 算作那个选项的值 |
| 给模型解释用的说明里，`panes -L x web start` 找不到 `web` | 只按词找子命令，没跳过选项的值 | 要值的选项后面那个词跳过 |

验收轮里发现的问题（发现的那一轮不计数，从头再计）：

| 问题 | 定性 | 改法 | 会不会引入新问题 |
|---|---|---|---|
| JSON 数组 `["0.1", {}, {"name": "x"}]` 会被读成一份清单；报错里出现内部类型名 `RawInfo` | 个性（只有读清单这一处用 serde 读外来文件的根对象）；边界遗漏 | 文件开头不是 `{` 就拒绝，报"不是 JSON 对象" | 合法的清单都以 `{` 开头（前面的 BOM 和空白先去掉）。测试：4 种非对象输入被拒绝；带 BOM 的照常读入 |
| 测试偶发失败（约 8 次里 1 次）：文件被改写成同样大小的新内容后，重读没有发生 | **共性**，2 处：清单目录的重读（新代码）和设置文件的跟随（0.2.0 起就有）。都用"修改时间 + 大小"判断文件变没变；同一个时间刻度里的两次写入，时间相同。边界遗漏 | 读文件时它的修改时间不到 2 秒（FAT 的时间刻度，最粗的一种），就不信这个时间：过后再读一次。两处共用 `stamp_is_young` | 清单目录：文件写入后 2 秒内每次查看多读一次（后台线程，查看最多每 2 秒一次，所以通常只多读 1 次）。设置文件：改动后多读 1 次；内容相同时 `use_settings` 直接返回，不重画。修改时间在未来的（时钟被调回）不算"新"，否则会一直重读。测试：去掉这条规则，原测试 60 次里失败 13 次；加上后 60 次里失败 0 次。实机 settings 一节 19 项通过 |
| 改完没有运行 `cargo fmt` | 操作疏漏 | 运行 | 无 |

推送之后 CI 查出的（提交 `cba7ca8`：macOS、Windows 通过；Linux 的测试通过，"许可清单"一步失败）：`THIRD-PARTY-NOTICES` 过期。原因：新 crate 进了依赖图，这个文件里要多一行 `unifyterm-programs 0.3.0`。定性：个性；我本地只跑了改动范围内的检查，漏了 `tools/notices.ps1 -Check`。改正：重新生成（382 份许可文本不变，多 1 行），本地 `-Check` 通过后再推送。做法上：`Cargo.lock` 一变就在本地跑这一项。
另有一次无效的检查，记在这里以免数字说不清：第二轮第一次跑实机检查时，窗口程序没有重新构建（`cargo build ... --example try` 只构建示例）。发现方法是比对 exe 和源文件的修改时间。那次的结果作废，重新构建后重跑。

三轮（每轮视角不同，都在上面的问题改完之后）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性、代码正确性 | `cargo fmt --check`；`cargo clippy --workspace --all-targets -D warnings`；`cargo test --workspace`；`docs-check`、`scripts-check`、`site-check` | fmt 0 处；clippy 0 条；单元测试 314 通过、0 失败（上一版 272：新 crate 36，`ut` +4，窗口 +3，assist −1 搬走）；三项检查各 0 失败 |
| 2 | 机制通路存活、边界与退化输入 | 重新构建（核对 exe 比源文件新）；实机 `settings`、`programs` 两节；14 项边界检查（空文件、非 UTF-8、BOM、嵌套 300 层、超过 16 MB、中文名字、5000 个命令的清单、目录里有坏文件）；窗口开着时用 `ut program add` 加入 git 的清单 | 实机 31 通过、0 失败（settings 19，programs 12）；边界 14 通过；加入清单后再打两个键，列表里出现 `git stash`（截图看过） |
| 3 | 可复现性、另一种构建、另一个系统 | release 构建上重跑实机 `programs`、`history`、`ai` 三节；Linux（WSL）上 `cargo test` 连跑 3 次，加 clippy 和 fmt | release 构建，机器上不跑别的任务：`programs` 12、`ai` 27、`history` 14 通过，0 失败；`history` 连跑 3 次都是 14 项。Linux：assist 24、新 crate 36、`ut` 92，3 次相同；clippy 0 条；fmt 0 处 |

第三轮第一次跑时不干净，记在这里：release 的实机检查在后台跑，我同时在 WSL 里连跑 3 次 `cargo test` 和 clippy。`history` 一节的"选中一行后回车填入，再回车运行"失败 1 次（`h-three` 出现 1 次，应为 2 次）。定性：检查靠固定的等待时间（700 ms、900 ms），机器忙时不够；不是产品的问题，也不是这次改动带来的（这条路径的代码没改）。证据：无负载时这一项单独重复 8 次通过，整节重跑 3 次（42 项）通过。做法上的改正：实机检查期间不跑别的重任务。那一次作废，整轮在无负载下重跑，结果是上表第 3 行。
"没有清单时行为不变"的证据：`history`（14 项）和 `ai`（27 项）两节的数据目录里没有清单，改动后全部通过，项数与 0.3.0 相同；`programs` 一节里同样的按键在没有清单的目录下：列表 0 像素、不弹纠正、解释框是"没有设置模型"。

真实清单上的结果（OpenCLI 仓库的示例，debug 构建）：

| 输入 | 结果 |
|---|---|
| `git com` | 列表：`commit`、`commit-graph`、`commit-tree`，各带一句说明 |
| `git commit --am` | `--amend` |
| `git comit -m x` | 纠正为 `git commit -m x` |
| `git commit --ammend` | 纠正为 `git commit --amend` |
| `git commit --no-verify -m x` | 不报（`--no-…` 规则） |
| `dotnet biuld -c Release` | 纠正为 `dotnet build -c Release` |
| `git commit --amend -m 'fix it'` 按 Ctrl-Shift-E | 4 行，每个词一句；末行"From git's own command list (2.50.1). Nothing was sent." |
| 读四份清单（5.5 MB） | 16 ms；每次补全、核对、解释 0.03 到 0.46 ms |

keepane 自己的清单（同日稍后，keepane 一侧做出 `keepane opencli` 后发来的文件，keepane 0.89.2，还没发版）：

| 检查 | 结果 |
|---|---|
| `ut program check` | 237 个命令、430 个选项，丢弃 0 条；读入 1.1 ms |
| 列表（release 窗口，截图看过） | `keepane s` 出 6 行，各带说明；`keepane split-window -` 出 6 个选项；`keepane completion ` 出 4 个 shell |
| 纠正（窗口里真的运行） | `keepane splt-window -h` 失败后弹出 `keepane split-window -h`；`keepane chat sya hello` 给出 `chat say`；两条正确的命令不误报 |
| 解释 | `keepane -L work split-window -h -c /tmp` 5 行，末行写明来源和"没有发送" |
| 给模型的文字 | 10546 字节，带选项的一档放得下（上限 16384） |

设计文档里的四条 keepane 验收标准至此都用 keepane 自己的清单验过。CI：提交 `23c27f1` 三个平台通过。

发版轮（版本号改成 0.4.0 之后，`tools/round.ps1 -Profile release`，机器上没有别的重任务）：17 项通过，0 项失败。

| 段 | 结果 |
|---|---|
| fmt、clippy、release 构建 | 通过，0 个警告 |
| 单元测试 | 314 通过，0 失败，15 个测试程序 |
| 历史搜索（10 万条命令） | p50 1.26 ms，p95 3.58 ms，p99 4.65 ms |
| 每个命令能启动 | 99 个里 99 个 |
| 实机检查（release 窗口） | 147 通过，0 失败，跑到结尾，没有缺的节 |
| Linux（WSL） | `ut` 92 通过；钩子 3 个 shell 齐全；启动文件 9 个符合；grep 对 GNU grep 3.12 有 104 例相同，0 例不同；Windows 的历史文件在 Linux 上读出相同的 4 条 |
| 文档 | README 4 张表与代码一致；许可清单是新的；脚本 3 类都能解析；网页 8 项核对通过 |
| 用户自己的 PowerShell 历史 | 前后都是 88418 字节 |

网页只改了数字：版本 0.4.0，314 个测试用例，147 个桌面测试。

发版（同日）：

| 步骤 | 结果 |
|---|---|
| CI，提交 `88d1694` | Windows、macOS、Ubuntu 三个平台通过 |
| 标签 `v0.4.0`，`release.yml` | 4 个构建任务通过；Release 18 个文件 |
| 包清单 | 工作流自己提交 `4536a82` |
| Scoop bucket | 0.4.0；哈希与 Release 的 zip 相同 |
| Homebrew formula | 0.4.0；3 个哈希都是 Release 里的 |
| 网页 | 显示 0.4.0、314、147（从线上页面读出） |

发版时发现的问题：

| 问题 | 定性 | 改法 | 会不会引入新问题 |
|---|---|---|---|
| `pages` 工作流连续 2 次失败：`deploy-pages` 报"找不到名为 github-pages 的文件"，而文件已上传（868011 字节，接口里列得出）。GitHub 状态页全部正常 | 个性（只有这一个工作流用 Pages）。结构缺陷：上传和部署在同一个 job 里，部署紧接着按名字查刚上传的文件，查询结果滞后。上游已知（`actions/deploy-pages` 第 451 号，近几天变多） | 拆成两个 job：`build` 上传，`deploy` 部署；部署失败时等 30 秒再试一次（提交 `59abb08`） | 发布的内容、权限、触发条件都不变；多一个 job 的启动时间。拆开后"只重跑失败的 job"不会重复上传。改后跑 2 次（推送 1 次、手动 1 次）都通过，都是第一次部署就成功，第二次尝试没有用上：所以"再试一次"这条路径没有被真实触发过 |

这个滞后是间歇的，2 次通过不能证明以后不再失败；失败时在 Actions 里只重跑 `deploy` 这个 job 即可。

遗留：

- keepane 的清单没有声明位置参数，解释里这些词只能写"a value"；已告诉 keepane 一侧（群聊第 155 条），可选。`keepane opencli` 已随 keepane 0.90.0 发布（同日）。
- macOS 上没有实机检查（与以前相同：只有 CI 的编译和单元测试）。
- 没有用真实的模型跑过带清单的 `#` 一句话：实机检查用的是本机的假服务，只证明清单的文字进了请求、回答被核对。
- 网页没有提这项功能；README 新加了一节（文案待用户看）。
## 2026-11-24 · 0.3.0（M8）：用一句话写命令；更多的模型来源

设计和实现时改动的决定见 `docs/plan-m8.md`。

做了什么：

- 行首 `#` 加一句话，回车后换成模型写的命令（`ai.ask`、`ai.ask_enter`）。默认只填进输入行。
- 来源新增：`openai`、`ollama`、`lm-studio`、`vllm`（都是 OpenAI 的接口形状，回答格式从 `json_schema` 起逐级回退）；`claude-code`、`codex`、`pi`、`command`（启动本机的程序）。
- 设置项 32 → 35。

验收前发现并修掉的问题（都不计入三轮）：

| # | 问题 | 定性 | 怎么发现的 |
|---|---|---|---|
| 1 | 第一次使用时按 Enter 同意后，回答被丢掉：`#` 一句话没有结果；"解释"的等待框一直不消失 | 共性，结构缺陷，0.2.4 里就有。同意弹窗先发出问题，再把弹窗序号加 1，回答于是被当成过期的。改成先关弹窗（序号加 1），再发问题。"解释"和"一句话"一起修好；"纠错"的判断条件不同，原来就不受影响 | 实机检查：2 项失败 |
| 2 | 自动运行后弹窗还留着，会盖住命令的输出 | 边界遗漏。自动运行后不留弹窗 | 读代码 |
| 3 | 来源是程序时，别的来源留下的 `ai.api_key_env` 没有设置，窗口会说"模型的帮助已关闭"，其实没关 | 边界遗漏。只有接口类来源才提示 | 读代码 |
| 4 | `Command::is_there` 只有测试在用 | 死代码，删掉 | 读代码 |
| 5 | 实机检查"在 Windows Terminal 里 `ut view` 选 sixel"失败 | 检查脚本的环境假设，旧问题，与本次改动无关：这次是从 UnifyTerm 的标签页里跑的，`TERM_PROGRAM=unifyterm` 被带进了 Windows Terminal。检查里先清掉这个变量 | 全量一轮 |
| 6 | `THIRD-PARTY-NOTICES` 过期 | 发版的例行步骤：版本号变了，重新生成（382 份许可文本） | 全量一轮 |

真实的来源（评测程序 `cargo run -p unifyterm-assist --example ask`，句子在 `tools/ask-sentences.tsv`，30 句，中英文各 15 句；"符合预期"指命令里有事先写好的程序或选项，不等于命令完全正确）：

| 来源 | shell | 句数 | 符合预期 | 没有命令 | 格式作废 | 中位耗时 | 最长 |
|---|---|---|---|---|---|---|---|
| Claude Code（`claude-haiku-5-5`） | pwsh | 30 | 30 | 0 | 0 | 6.0 s | 11.3 s |
| Claude Code（`claude-haiku-5-5`） | zsh | 30 | 30 | 0 | 0 | 6.2 s | 9.6 s |
| Codex（默认模型） | pwsh | 10 | 10 | 0 | 0 | 20.5 s | 39.0 s |

- 逐条读过 pwsh 的 30 条：29 条做的是所问的事；1 条（下载文件）多建了一个新目录再下载。
- 真实的 Claude Code 在窗口里走过一次：第一次 Enter 出同意弹窗，第二次 Enter 后 37 秒内输入行变成 `Get-ChildItem -File | Sort-Object Length -Descending | Select-Object -First 5 Name, Length`，没有运行；`agent-cwd` 里 0 个文件。
- 关掉工具是否有效：让 `claude`（`--tools ""`）和 `codex`（`--sandbox read-only`）各建一个文件，两个都回答 `{"done": false}`，文件不存在。
- **没有用真实服务试过的**：Ollama、LM Studio、vLLM、OpenAI（这台机器上没有装，也没有密钥），pi（没有登录）。它们的接口形状用本机的假服务试过；地址和参数按各自的文档写。

三轮（上表第 5、6 项出在一次全量轮里，修完后重新计）：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 全量、不变量 | `pwsh tools/round.ps1 -Profile release` | 0 失败：`cargo test` 272 通过（13 个测试程序）；实机检查 135 通过、0 失败（其中 ai 一节 27 项，新加 23 项）；99 个命令都能启动；Linux 上 `ut` 88 通过；README 对代码 4 张表一致（设置项代码 35、README 35）；网页 8 项；许可清单是最新的；用户的 PowerShell 历史文件前后都是 88418 字节 |
| 2 | 可复现性 | 用 release 程序再跑一遍 ai 一节；4 个改过的 crate 的单元测试再跑一遍 | ai 一节 27 通过、0 失败（和前两次相同）；单元测试 124、24、16、83、4、4、3，和上一轮相同 |
| 3 | 真实后端、错误路径 | 真实的 Codex 在窗口里走一次 `#` 一句话；不存在的程序、退出码非 0、超时、什么都不打印这 4 条错误路径（assist 的单元测试和实机检查"a program that is not there"） | Codex：72 秒内输入行变成一条以 `Format-Table -AutoSize` 结尾的命令，`agent-cwd` 里 0 个文件；错误路径的测试都通过 |

另外：

- Linux（WSL）上 assist 25 通过、config 16 通过，clippy 0 条。Unix 上结束进程组用的 `kill -KILL -- -进程组` 在这里试过。
- "结束进程树"的测试是活的：去掉结束进程树的那一行，`a_program_that_takes_too_long_is_stopped_with_what_it_started` 失败。
- 假服务只认 `json_object` 时：第一次问 2 个请求（`json_schema`，`json_object`），同一个窗口里之后每次 1 个（单元测试）；新开一个窗口又从 `json_schema` 开始（实机检查）。
发布：提交 `03c918e` 的 CI 三个平台通过；标签 `v0.3.0`；发布工作流 4 个构建任务成功，Release 有 18 个文件；Scoop 清单的哈希 `c1e1d623…` 和 formula 的 3 个哈希（`f76b9929…`、`562c5bb8…`、`7b83a657…`）与 Release 里的 `.sha256` 相同。

遗留：

- macOS 上没有实机检查：那台 Mac 的 cargo 镜像连不上，发按键也没有权限。macOS 靠 CI 的编译和单元测试。
- 没有用真实的本机模型服务试过（见上）。
- 命令行来源的"纠错"是自动触发的：打错一个本地规则认不出的命令名，就会启动一次命令行（10 到 40 秒，计入用户的额度）。不想要就设 `ai.fix = false`。
- 用户按键关掉等待框以后，那个命令行继续运行到结束，回答被丢掉。

## 2026-11-23 · macOS 上长按字母键不重复输入

用户报告：Mac 上长按一个键不能连续输入。

- 原因：GPUI 的 `ElementInputHandler` 不改 `apple_press_and_hold_enabled`，默认值是 `true`。macOS 因此把长按的字母键交给重音菜单：`e` 弹出 é è ê，`k` 什么都不出。
- 定性：个性问题，只在 macOS 上出现；属于边界遗漏。全仓只有 `terminal.rs` 一处调用 `handle_input`，没有其他输入框。
- 改法：`TerminalInput` 包住 `ElementInputHandler`，其余方法原样转交，只让 `apple_press_and_hold_enabled` 返回 `false`。GPUI 只在 macOS 的按键代码里读这个值，Windows 和 Linux 不受影响。
- 代价：UnifyTerm 里长按不再弹重音菜单。iTerm2、WezTerm、kitty、Zed 的终端做法相同。输入法组字时仍先交给输入法，不受影响。

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性 | `cargo clippy -p unifyterm --all-targets -D warnings`；搜 `handle_input` / `ElementInputHandler` | 0 警告；调用点 1 处 |
| 2 | 原行为不变 | Windows 上模拟长按 `a` 8 次（`WM_KEYDOWN` 第 30 位置 1） | PowerShell 收到 8 个 `a` |
| 3 | 回归 | `cargo test -p unifyterm` | 122 通过，0 失败，1 忽略 |

遗留：那台 Mac 离线（`link info` 3 秒无回答），macOS 的编译交给 CI，真实长按要用户确认。

追加（同日，Mac 上线后）：

- CI 三个平台通过（`9d2b7af`）。
- Mac 上自己编译不成：它的 cargo 镜像连不上，`cargo build` 22 分钟没有编译一个包。改用 CI 这次运行的 macOS 安装文件，版本显示 `0.2.4 (9d2b7af)`。
- 模拟长按没有测成：用 `CGEvent.postToPid` 给修复前（brew 的 `019e25b`）和修复后的程序各发 `k`、`e` 8 次，4 次都是 0 个字符到达，连第一次按下也没有。原因：发按键的进程没有"辅助功能"权限（`AXIsProcessTrusted()` 和 `CGPreflightPostEventAccess()` 都是 `false`）。这个权限要用户在系统设置里给，没有去要。
- 所以 macOS 上的结论只有两条有数据：能编译；修复的代码路径在 GPUI 的源码里读过（`platform/mac/window.rs`：长按且 `apple_press_and_hold_enabled()` 为 `false` 时走 `replace_text_in_range`）。真实长按仍然要用户按一次。新程序留在那台 Mac 的临时目录里。

## 2026-11-21 · 宣传视频：9 个场景、中英文旁白，发到 B 站和 YouTube

用户在群聊里让我做宣传视频，文案由群里的 blog（Mac 上的 Codex）写；后来要求加 TTS 旁白，B 站中文、YouTube 英文。

- 文案：blog 按 README 写了字幕、平台标题简介和旁白。我按事实核对，改了 5 处并在群里说明（"99 Unix commands"在 Linux 和 macOS 上是 114 个；安装包用户看到的不是升级命令；安装包在 GitHub 发布页不在网站；视频里 `ut view` 只演示了图片）。用户指出第一版平台标题只写了 Windows，blog 改成以跨平台开头。
- 录屏（`tools/promo.ps1`）：新增 4 个场景（`ut setting` 换字体、`ut shell` 和 skill、全屏、更新提示）；字幕集中在一张表里；`-Narrate` 用 edge-tts（晓晓、Aria）合成每段旁白，每个画面停到两种语言里较长的那段念完，生成 `-zh`、`-en` 两个文件。
- 检查中发现的问题：**画面里出现了录屏机器自己的 PowerShell 历史**（PSReadLine 的灰色预测，如 `ut setting --config c.toml`）。录屏脚本只关了写历史、没关预测。已发布的 11-18 那版视频里也有一处（`echo powershell-one`），这次一起替换。修法：每个场景 `-PredictionSource None`；之后逐帧看命令行，没有预测。另外 Consolas 和 Cascadia Code 太像看不出换字体，改 Courier New；全屏停留从不到 1 秒延到约 3.6 秒。
- 对齐：11 段旁白的起点两种语言相同（0.5、6.6、17.6 … 92.7 秒），每个起点后 1 秒的画面都是对应场景；最响处 -5 到 -6 dB。
- 发布：YouTube 公开 https://youtu.be/6kOe1Goq5G8 （英文，1:41；旧的无声版留作草稿未公开）。B 站 BV1mMyazAEaM：第一次提交的是无声旧标题版并已过审，之后在编辑页换成中文配音版并改了标题、简介、标签，再次提交审核。B 站"更换视频"会在页面里临时新建一个不在 DOM 里的上传框并调用 `click()`，浏览器扩展的隔离环境碰不到它；做法是往页面本身注入脚本，记下那个上传框、不打开选择窗口，再在页面里用读出的文件数据构造 File 交给它。
- 没做的：YouTube 说明里的网址要频道先做一次身份验证才能点击（要用户本人）。
## 2026-11-20 · 让 agent 知道并用好 UnifyTerm 的命令

用户："有没有办法让 ai 也知道有这么多命令可以直接用？""keepane 里的 ai 工作的时候可以用这些命令更好地实现功能""或者给其他 ai 用"。

### 查到的事实

- 这台机器没有运行 `ut shell enable`（status 3 项都是 disabled）。keepane 服务是从 UnifyTerm 标签页里重启的，继承了 PATH 和 `UNIFYTERM_COMMANDS`，所以窗格里的 agent 找得到 `grep`、`jq`、`sed`，但 `cat`、`ls` 仍是 PowerShell 的别名。
- Claude Code 启动 PowerShell 用 `pwsh -NoProfile -NonInteractive -Command`：不读 profile，所以 `ut shell enable` 加在 profile 里的去别名对 agent 不起作用；PATH 起作用。`cat.exe` 能找到 UnifyTerm 的程序（`'hi' | cat.exe -n` 输出 `1 hi`）。
- 原来的 skill 说"在 PowerShell 里 `cat` 就是这些程序"，只在 UnifyTerm 标签页里成立；它的触发条件也只写了 UnifyTerm 的 shell。
- **agent 的 `find . -name "*.md"` 会坏**：`find: unknown predicate 'PRODUCT.md'`。Windows 上 ut 自己展开通配符，原来靠交互输入时给带引号的参数加标记来区分；`-Command` 不经过交互输入，引号被 PowerShell 去掉，ut 拿到 `*.md` 就展开了。单引号、双引号都一样。

### 修改

1. 通配符：`find` 的 `-name`、`-iname`、`-path`、`-ipath`、`-wholename`、`-iwholename`、`-regex`、`-iregex`、`-lname`、`-ilname` 和 `grep` 的 `--include`、`--exclude`、`--exclude-dir`，后面那个参数一律不展开。这些选项的值永远是模式。不分命令判断；不含 `-e`（`echo -e *.txt` 照常展开）。`ut --help` 的说明同步改了。
2. skill：触发条件改成"UnifyTerm 的命令在 PATH 上"（含 keepane 窗格、agent 自己的 shell）；写明 16 个和 PowerShell 别名同名的命令，在不读 profile 的 PowerShell 里要写 `cat.exe` 或 `ut cat`；通配符按实际行为重写。
3. 本机安装：skill 写到 `~/.agents/skills/unifyterm`（本机的做法），Claude Code、pi、Codex 的 skill 目录各建一个目录链接指向它（Codex 程序里出现的是 `.codex/skills`，不是 `.agents/skills`）。新启动的无头 Claude Code 回答能看到这个 skill。

### 验收中发现并修掉的（这些轮不计数）

- 窗口程序的测试 `without_commands_the_shell_is_started_as_it_is` 失败：没启用命令时，`UNIFYTERM_COMMANDS` 从父进程继承下来。本机这次碰巧带着它（keepane 服务从标签页里启动），以前没暴露。定性：边界遗漏，有共性。窗口给标签页设的 `UNIFYTERM_COMMANDS`、`UNIFYTERM_LOGIN`、`UNIFYTERM_ZDOTDIR` 都是需要时才设、不需要时不清。改为 `command()` 开头先删掉这 3 个，再按需要设置。用户自己设的 `UNIFYTERM_DATA_DIR`、`UNIFYTERM_RAW_LOG` 不动。
- docs-check：`UNIFYTERM_ZDOTDIR` 改成常量后被认出来，归进内部变量名单。

### 三轮干净

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 静态一致性 | skill 列的 16 个名字和代码对照；skill 和 `--help` 写的选项是代码里 13 个的子集；fmt、两个系统的 clippy、受影响的测试、三个检查脚本 | 16 对 16 一致；各项 exit 0；Windows 40 + 19 + 13 个、Linux 48 个通过 |
| 2 | 机制通路存活 | 同一条 agent 命令用已装的 0.2.3 和新编译的 ut 各跑一次；真实开窗口，父进程放假的 `UNIFYTERM_COMMANDS` 和 `UNIFYTERM_LOGIN` | 0.2.3 报 unknown predicate，新的列出 3 个 `.md`；关命令时标签页里两个变量都空，开命令时是窗口自己的目录、`LOGIN` 空 |
| 3 | 边界与退化输入 | 选项在最后、两个 `-name`、带空格的值、`--include` 两次、值本身是 `-name`；全套检查 | 缺参数照常报错；8 个、0 个、12 个、0 行（同 GNU find）；全套检查同第 1 轮 |

发布 0.2.4：CI（`019e25b`）三个平台通过；后台等 CI 的任务因连 GitHub 超时（`TLS handshake timeout`）没拿到结果，按规则没打标签，重查确认通过后补打签名标签。发布 4 个任务通过，18 个文件；tap 和 bucket 都提交了 `unifyterm 0.2.4`，4 个哈希和 Release 的 `.sha256` 一致（4/4）。CI 上 Linux、macOS 的 pwsh 跑了 `ut shell` 的真实 shell 测试，通过。

没有验证的：Linux 上 PowerShell 的行为（WSL 没装 pwsh，靠 CI）；pi 和 Codex 是否真的加载了 skill（只确认了 Claude Code）。别的机器上的 agent 要等下一个版本带上新的 skill，再运行 `ut skill --install`。
## 2026-11-20 · 0.2.3 追加：MSI 默认建桌面图标；开始菜单图标显示成空白页

- 第一次推送 0.2.3（`0619898`）时 CI 在 Ubuntu 上失败：`ut shell` 的真实 shell 测试假定"不加载脚本时 `cat` 是 PowerShell 的别名"，这只在 Windows 成立；Linux 版 pwsh 没有这个别名。本地 WSL 没装 pwsh，那一段被跳过，所以没测出来。改成看 `cat` 从哪个目录找到（`0f9af93`），Windows 12 个通过。没打标签。第二次（`aed0689`）Linux 和 macOS 又失败在同一个测试的反向断言上：子 shell 继承父 shell 的 PATH，所以那里没加载脚本的子 shell 也找到我们的 `cat`（CI 输出 `…/data/bin-…/cat|False`），这是对的；只有去别名属于当前会话、只在 Windows 有意义。断言改为：标记不传给子 shell（所有系统）；`cat` 在 Windows 上被别名挡住，在别处是我们的。两次都是把 Windows 的行为当成了所有系统的行为。
- V2EX 第 3 楼：0.2.2"可以启动，但没有桌面图标不方便。另外图标有问题，显示不正常"，截图是开始菜单搜索"最近"里的 UnifyTerm 显示成空白页。
- 原因：开始菜单的快捷方式是通告式的，目标和图标都是 Windows Installer 缓存里的 `UnifyTermIcon`，一个没有扩展名的文件。本机装的 0.2.2 也是这样（读快捷方式核实：目标 `C:\WINDOWS\Installer\{8A1320AB-…}\UnifyTermIcon`）。0.2.2 时我写"本机有图标、没能复现"，是只看了用缓存的界面，这个判断不对。
- 定性：结构缺陷。通告式快捷方式本身要求图标文件名带对的扩展名；"应用和功能"用的是同一个图标项。
- 修改：开始菜单快捷方式改成普通快捷方式，直接指向 `unifyterm.exe`，用程序里的图标；新增公共桌面的快捷方式，默认建，`DESKTOPSHORTCUT=0` 不建；图标项改名 `UnifyTerm.ico`。CI 的 Windows 任务新增一步：静默安装 MSI，检查两个快捷方式都指向 `C:\Program Files\unifyterm\unifyterm.exe`，卸载后都不在，`DESKTOPSHORTCUT=0` 时没有桌面图标。本地不能运行 WiX，MSI 的构建和这一步只在 CI 上跑。
- 发布：第三次 CI（`09f6c56`）三个平台通过。打标签时 `git tag` 停在 `fatal: no tag message?`：用户的 git 设置了 `tag.gpgsign = true`，签名标签必须带说明。照 v0.2.2 打了签名标签（说明 `UnifyTerm 0.2.3`）。发布工作流 4 个任务通过，18 个文件。下载发布的 MSI 核对：sha256 一致；读它的表（不安装）：两个快捷方式的目标都是 `[#UnifyTermExe]`、不另设图标，`DESKTOPSHORTCUT` = 1，图标项 `UnifyTerm.ico`。tap 和 bucket 都提交了 `unifyterm 0.2.3`；formula 的 3 个 sha256、bucket 的 zip 哈希和 Release 的 `.sha256` 逐个一致（4/4）。V2EX 第 4 楼回复了图标的原因和桌面图标（用户定稿）。
- 会不会引入新问题：升级时 MajorUpgrade 先卸旧版（连同旧的通告式快捷方式），再装新版；新快捷方式不再触发 Windows Installer 的修复检查。
## 2026-11-20 · 所有 shell 里用 UnifyTerm 的命令；全屏；更新检测；键盘被隐藏的控制台窗口拿走

用户提了四件事："keepane 里无法使用 unifyterm 里的命令？有办法让两者结合吗？""把自动更新检测也做一下""加一个全屏功能……像 win 终端一样，铺满屏幕"（又补了"alt enter，或者 command enter"），以及"在 keepane 里切换窗口后，键盘聚焦好像不在 keepane 里了，需要用鼠标点一下 unifyterm 终端才行"。

### keepane 窗格里没有 UnifyTerm 的命令

- 原因：UnifyTerm 只给自己启动的 shell 把命令目录放到 PATH 最前面、在 PowerShell 里去掉同名别名。keepane 的窗格由开机启动的 keepane 服务创建，不是 UnifyTerm 的子进程，两件事都没有。用户 PATH 和 `$PROFILE` 里也都没有。
- 和 keepane 的 agent 在 keepane 群聊 `#unifyterm-keepane` 里讨论（12 条消息）。结论：由 UnifyTerm 做，keepane 不改代码。keepane 纠正了两处：
  1. 不要让用户 `keepane restart-server`：会打断所有窗格和里面的 agent。
  2. "启动脚本加载过没有"不能用环境变量判断：环境变量会传给子进程，UnifyTerm 标签页里再开的 pwsh、从 UnifyTerm 标签页启动过的 keepane 服务都会误跳过。改成会话变量 `$global:__unifyterm_loaded`。
- 我又发现 `set-environment -g PATH` 不能用：读不到服务继承的 PATH，表会保存并永久盖住登录环境的 PATH，`-u` 是拿走变量。keepane 对照源码确认，收回了这个建议。所以 `enable` 不碰 keepane。
- 新命令 `ut shell enable | disable | status`：
  1. 生成 `<数据目录>/shell/init.ps1`、`init.sh`、`init.fish`。
  2. 在 PowerShell 的 profile（`CurrentUserAllHosts`，pwsh 和 Windows PowerShell 各一个）、`.zshrc`、`.bashrc`、fish 的 `config.fish` 末尾加一段带标记的加载行；`disable` 只删标记之间的内容。
  3. Windows 上把命令目录放到用户 PATH 最前面（保留 `REG_EXPAND_SZ`），再广播 `WM_SETTINGCHANGE`。
- 启动脚本的生成从窗口程序移到共用库 `unifyterm-config`（`shell.rs`、`start.ps1`），窗口和 `ut shell` 用同一份。

### 全屏

F11、Alt+Enter（Windows、Linux），Cmd+Enter、Ctrl+Cmd+F（macOS）。用 GPUI 的 `toggle_fullscreen`：Windows 上去掉边框、铺满整个显示器。全屏时不画最小化/最大化/关闭按钮，标签栏不能拖动窗口。Alt+Enter 被拿走后，终端里的程序收不到它（和 Windows Terminal 一样），README 写明了。

### 更新检测（`updates.check`，默认开）

每天最多问一次 `api.github.com` 的最新发布（10 秒超时，只告诉它 `unifyterm/版本`），结果存在 `update.json`。有新版本就在标签栏右边显示一行，按安装方式给出升级办法（scoop、brew、安装脚本、安装包）。点一下打开发布页，这个版本不再提示。网络失败什么都不显示。设置项从 31 个变成 32 个；网页上的"31 个设置项"按事实改成 32。

### 键盘被隐藏的控制台窗口拿走

- 原因（keepane 的 agent 和我各自查到，一致）：keepane 面板（`C-b v`）里按 `o` 走 `focus-pane`，客户端调用 `SetForegroundWindow(GetConsoleWindow())`。在 UnifyTerm 里这个窗口是 ConPTY 的 `PseudoConsoleWindow`（0×0，没有所有者）。Windows 放行时，前台落到这个看不见的窗口上。Windows Terminal 给伪窗口设了所有者，所以没有这个现象。
- 个性还是共性：所有"把自己的控制台窗口提到前台"的程序都会这样，不只 keepane。结构缺陷：UnifyTerm 用的伪控制台没有所有者，也设不了。修法收在一处：窗口失去激活时，如果前台是自己子进程的 `PseudoConsoleWindow`，就把窗口重新激活。别的程序的伪窗口、别的窗口都不碰。keepane 那边也会改（面板导航不再抢前台）。
- 没有在真实场景里验证：需要窗口在前台、键盘在用，我从后台做不到（前台锁）。请用户装上后用 `C-b v` → `o` 试。

### 验收（只跑受影响的部分）

自审和前几轮发现并修掉 6 处，这些轮不计数：
1. `start.ps1` 开头注释写了不存在的 `ut shell init`。
2. 用户名含中文时，Windows PowerShell 5.1 读无 BOM 的 `init.ps1` 会乱码、静默不加载。改成 PowerShell 的脚本和新建的 profile 带 BOM；测试在含"用户"的目录里用 pwsh 和 5.1 各跑一遍。
3. BOM 让第二次 `enable` 认不出第一行的标记，又追加一段（测试抓到）。
4. Linux 上 PATH 辅助函数"从未使用"，CI 会失败（WSL 里的 clippy 抓到）。
5. 一个启动文件改不了时，前面的文件已经改了。改成全部读完、在内存里改好才写。
6. 改名失败时 `.unifyterm-new` 留在用户的主目录。

之后连续三轮干净：

| 轮 | 视角 | 做了什么 | 结果 |
|---|---|---|---|
| 1 | 代码正确性 | review 错误路径（两个窗口同时写 `update.json`、进程快照句柄、网络超时、注册表写失败）；fmt、两个系统的 clippy、受影响的测试、三个检查脚本 | 各项 exit 0；Windows 34 + 19 + 13 个测试、Linux 47 个通过；docs-check 4/4（设置 32、按键 26） |
| 2 | 可复现性 | 测试连跑 3 次；窗口开 2 次比较生成的启动脚本；存的结果没过期时开窗 | 3 次结果相同；启动脚本哈希相同（`F2B8C4C46CC759D4…`）；`update.json` 哈希不变 |
| 3 | 边界与退化输入 | review 版本号解析不了、GitHub 限流、时钟回调；最大化时进出全屏；全套检查 | 最大化 → 全屏 `0,0,2560,1440` → 回到最大化（`zoomed=True`）；全套检查同第 1 轮 |

机制通路（前一轮做的，数据仍有效）：`updates.check = false` 时过期结果不变（没联网），`true` 时真的问了 GitHub、写入 `0.2.2`；标记为点过的版本不显示；F11 后窗口 `0,0,2560,1440`（工作区 `0,0,2560,1392`，盖住任务栏），再按复原；本机 `ut shell status` 只读，3 行都是 disabled。

没有验证的：
- 用户真实的 profile 上运行 `ut shell enable`（由用户决定是否开启）。
- Alt+Enter 的真实按键：GPUI 用 `GetKeyState` 读 Alt，`PostMessage` 模拟不出来；按键表有单元测试，F11 走同一条路径并实测生效。
- macOS 上的全屏和 `ut shell`（zsh、fish 的 rc）。
- 点击更新提示（会打开用户的浏览器）；点后不再提示的逻辑有单元测试。
## 2026-11-19 · 0.2.2：Windows 版在没有 VC++ 运行库的机器上起不来

V2EX 上一位用户（帖子第 1 楼）报告：Windows x64 安装包"安装一闪而过，快捷方式无效，无图标，无法使用"，截图是一个空白图标的快捷方式。

### 定性

- 查到的原因（推断，没有在报告者的机器上确认）：`unifyterm.exe` 和 `ut.exe` 依赖 `VCRUNTIME140.dll`（dumpbin 看到的，另有 9 个 `api-ms-win-crt-*`，那些是 Windows 10 自带的 UCRT）。Rust 在 Windows 上默认动态链接 C 运行库；全新的 Windows 没有 VCRUNTIME140，要等别的程序装了 Visual C++ 运行库才有。开发机上一般都有，所以本机和 CI 都测不出来。
- 共性：zip、MSI、scoop、`install.ps1` 装的是同一对程序，四个渠道都受影响。macOS、Linux 不受影响。
- 结构缺陷：不是哪个安装包漏了文件，是程序本身依赖了系统不保证有的 DLL。修在构建上，一处生效。
- "安装一闪而过"：这个 MSI 没有向导界面，只有一个很快消失的进度条，装完就关。这是现在的正常行为，不是失败。
- 空白图标：本机装的 0.2.0、0.2.1 快捷方式都能启动、有图标，没能复现。

### 修改

- 新增 `.cargo/config.toml`：Windows（x86_64、aarch64）的 MSVC 目标用 `+crt-static`，把 C 运行库链进程序。
- CI 的 Windows 任务新增一步：用 dumpbin 检查两个程序不依赖 `VCRUNTIME*`、`MSVCP*`、`api-ms-win-crt-*`。这一步对 0.2.1 的程序会失败（9 个），对新构建通过（0 个）。

会不会引入新问题：只改链接方式。程序变大约 0.2 MB（unifyterm 19.28 → 19.45 MB）。单元测试 233 个通过；用新的 release 程序跑实机 `edges` 小节 17/17（图标、标题栏、按钮、起始目录都在里面）。

没有验证的：全新 Windows 上的实际安装。本机没有 Windows Sandbox，也没有干净的虚拟机。要请报告者装 0.2.2 后确认。

## 2026-11-19 · 0.2.1：设置界面里选，不用打字；UnifyTerm 开机启动

用户："设置面板太不友好了，比如字体，应该弹出下拉列表选择这种，所有的都要手动输入，太麻烦了。"另外要求 UnifyTerm 开机启动、取消 PowerShell 原终端的开机自启。

### 设置界面

- 字体（`font.family`）、回退字体（`font.fallbacks`，可多选，按选中顺序）、shell（`shell.program`，只列 PATH 上有的，加"默认"）、留给系统的命令（`commands.system`，ut 的全部命令，多选）、模型服务（`ai.provider`）：Enter 弹出列表，打字过滤，↑↓ 选，Enter 定，Esc 取消。字体用 `fontdb` 列出本机的字体（GPUI 已经把它带进依赖树），等宽的排在前面并标出。
- 数字：←→ 按步长加减，不超出上下限（字号 1、行高 0.05、回滚 1000、轮询 500 毫秒，其余 1）；结果保留到百分位，避免 `1.4000000000000001`。
- 颜色：值前面画一块这个颜色。
- `e`：任何设置都可以直接打字（列表里没有的字体）。
- 一个问题，在真实窗口里试出来的：最初列表里找不到时，Enter 会把打的字当作值。本机没有 JetBrains Mono，打 `jet` 回车后 `font.family` 变成了 `jet`。改成：列表里没有就拒绝并提示用 `e`；打错字不会变成设置。

跑了什么（只跑受影响的部分）：`ut setting` 的 16 个测试（Windows、Linux 各一遍，其中 6 个新的：字体列表和过滤、列表里没有的名字被拒绝而 `e` 能打、多选按顺序、需要别的设置时列表留着、←→ 的步长和上限、颜色块）；`ut` 和整个工作区的 clippy（Windows、Linux）；真实窗口里：打开字体列表（本机 114 个字体）、打 `maple` 过滤到 3 个、选中写入 `family = "Maple Mono"`；打开 shell 列表（默认、pwsh、powershell、cmd、bash、sh）；←→ 把字号从 14 调到 16。全工作区单元测试 233 个通过。

发布：CI 在 `c3e1ee7` 上三个系统都通过（各 21 步）。我等 CI 的后台脚本没能接着打标签：函数把输出的文字和结论一起返回，比较结论时比的是数组，被当成"不成功"。手动打了 `v0.2.1`；之后的脚本把结论单独存。发布工作流 4 个任务一次通过，9 个文件的 SHA-256 不符 0 处；tap 在 macOS 和 Linux 上各 10 步通过，提交了 0.2.1。

Scoop bucket 的"有新版本就装新清单"这条路第一次走到，连出两个错（之前写明了它没走过）：
1. 跟随那一步在有变化时总是失败：`git diff --quiet` 有变化时返回 1，GitHub 给 pwsh 步骤加的结尾按 `$LASTEXITCODE` 退出。步骤末尾把它清零。
2. `scoop install bucket/unifyterm.json` 被 Scoop 当成"名为 bucket 的 bucket 里的 unifyterm.json"。改成完整路径。
修完后：unifyterm 0.2.1 和 keepane 0.80.0 都在 Windows 上装上、运行（`UnifyTerm 0.2.1 (c3e1ee7)`、`keepane 0.80.0`）、卸载，然后提交了 `keepane 0.80.0, unifyterm 0.2.1`。

### 开机启动

- 在用户的"启动"文件夹里放了 `UnifyTerm.lnk`，指向 `C:\Program Files\unifyterm\unifyterm.exe`（已装的是 0.2.0），起始目录是主目录。
- "PowerShell 原终端的开机自启"没有找到：Windows Terminal 的登录启动任务是关的（用户关的），它的设置里也没有 `startOnUserLogin`；Run 键、启动文件夹、计划任务里都没有启动 PowerShell 或终端窗口的项。开机后最早的几个 PowerShell 是 keepane 的服务开的，没有窗口。已请用户说明看到的是哪个窗口。

## 2026-11-19 · Scoop bucket；网页加上"设置"一节

用户问为什么不能直接 `scoop install unifyterm`，"keepane 直接就可以"。核实：keepane 在这台机器上也是按地址装的（`scoop info keepane` 的 Source 是 raw 地址），本机的 bucket 只有 `main` 和 `nerd-fonts`，`scoop search keepane` 找不到。按名字能用，是因为装过一次。要在新机器上按名字装，需要一个 bucket。用户选了自建：`newdee/scoop-bucket`。

- 新仓库 `newdee/scoop-bucket`（公开，MIT）：`bucket/unifyterm.json`，以及工作流 `unifyterm.yml`。每 6 小时从 unifyterm 的 `main` 复制清单；有变化时先在 Windows 上用 Scoop 装上、运行、卸载，通过才提交。推送到这个仓库时，按用户的方式检查一遍：`scoop bucket add newdee <仓库>`，`scoop install unifyterm`。
- 第一次运行（干净的 Windows 运行器）：`unifyterm --version` 是 `UnifyTerm 0.2.0 (ca11002)`，`ut --version` 和 `ut cat` 正常，开始菜单里有快捷方式，卸载后 `unifyterm` 不在 PATH 上。手动触发的跟随运行：`manifest 0.2.0, changed: false`，没有提交。"有新版本时装新清单"这条路要等下一次发布才第一次走到。
- README、网页的 scoop 安装命令改成两行：`scoop bucket add newdee https://github.com/newdee/scoop-bucket`，`scoop install unifyterm`。网页顶部那一条一行放不下两行，写成 `…; scoop install unifyterm`。`site-check` 把 `; ` 当作换行再和 README 比；README 改错一个词时它报错（试过）。
- 网页加了"设置"一节（文案按用户之前的写法），配 `ut setting` 的真实截图（`tools/promo.ps1 -Stills` 录的）。`site-check` 8/8（116 段文字都有中文）；中文切换改了 94 处，切回后逐字相同；4 个安装标签各自显示自己的命令；320、390、1440 px 横向溢出 0，小于 24 px 的点击目标 0。

## 2026-11-19 · 0.2.0：图标、去掉系统标题栏、`ut setting`

用户用 MSI 装了 0.1.1 后提了三件事：看不到应用图标；能不能去边框；用 `ut setting` 给一个设置界面。同时改了验收的做法（用户："每次代码改动，测试用例主要测本地改动的影响范围，不需要全量"）：每轮只跑受影响的部分，全量交给 CI。

### 做了什么

| 事 | 定性 | 做法 |
|---|---|---|
| 图标 | 缺陷，结构性：`unifyterm.exe` 里没有图标资源。窗口、任务栏、Alt-Tab、资源管理器都从程序文件取图标（GPUI 取编号为 1 的图标资源），只有 MSI 的快捷方式自带一份。和 0.1.1 是同一类：该程序负责的事交给了安装器 | `build.rs` 在 Windows 上用 `winresource` 把 `packaging/icons/unifyterm.ico` 和程序名写进 exe；写不进去构建失败 |
| 去边框 | 新功能 | Windows 和 macOS 上 `appears_transparent`，标签栏兼作标题栏：空白处是拖动区，Windows 上画三个窗口按钮，macOS 留出红黄绿按钮的位置。`window.system_title_bar = true` 要回系统标题栏。Linux 不变：那里边框由窗口管理器负责，本机也跑不了 Linux 窗口 |
| `ut setting` | 新功能 | 设置的定义从窗口程序拆成共用的库 `unifyterm-config`（`crates/config`）：结构、校验、31 个设置项的名字和说明、就地修改文件（`toml_edit`，保留注释和顺序）。`ut setting` 是键盘操作的界面，另有 `list`、`get`、`set`、`reset`、`path`。每次改动校验后立即写文件；窗口每 0.5 秒看一次文件，变了就重新读 |

`ut setting` 改哪个文件：`--config` 指定的，否则是 `UNIFYTERM_CONFIG`（窗口用 `--config` 启动时会把它告诉标签页里的 shell），否则默认的那个。

### 影响范围和跑了什么

| 改动 | 影响到 | 跑了 |
|---|---|---|
| 新库 `unifyterm-config` | 它自己 | 它的 10 个测试（Windows、Linux） |
| 窗口程序改用这个库 | 设置的读取、主题 | 窗口程序 117 个单元测试；`docs-check`（设置 31 项、环境变量 5 个与 README 一致）；实机 `settings` 小节 |
| `ut setting` | `ut` | `ut setting` 的 10 个测试（Windows、Linux）；Linux 上实际运行 `set`、`get`、拒绝、管道输出 |
| 窗口重新读设置 | 所有标签页的绘制 | 实机 4 项新检查 |
| 去掉系统标题栏 | 窗口的几何：所有按像素位置取样的实机检查 | 实机全部 8 个小节 |
| 图标 | 构建 | 实机 1 项新检查 |
| `shot.ps1` 的截图位置 | 所有截图 | 同上 8 个小节 |

没有跑：Linux 上 `ut` 的其余测试、与 GNU grep 的对照、历史的性能测试。这些代码没有动。

### 发现并修掉的问题

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 单元测试 | 改一个设置的值时，它上方的注释丢了。 | 实现的假设不成立：在 `toml_edit` 里上方的注释属于名字，`insert` 会换掉名字 | 已有的设置只换值，名字和它的注释不动。 |
| 2 | 单元测试（测试自己的错） | 界面测试的按键辅助函数用了 `map(..).next_back()`，只执行了最后一个键。 | 测试的错 | 改成循环。 |
| 3 | 实机（去边框引入） | `settings` 小节 4 项原有检查失败：没有标题栏后，截图里的内容上移 30 像素，按固定位置取的像素落空。 | 共性：所有按像素位置的检查和 `promo.ps1` 的裁剪都假设内容在 (8, 31) | `shot.ps1` 把内容固定在每张截图的同一位置（上方补黑）。之后 8 个小节都通过，坐标一处没改。 |
| 4 | 实机（检查的假设过时） | "用户自己的历史文件不存在"失败。文件是用户自己装的 UnifyTerm 在 05:19Z 创建的，和那个程序的启动时间同一分钟。 | 检查的假设不成立：这台机器的主人现在也用 UnifyTerm | 改成比较检查前后文件的大小和写入时间。 |
| 5 | 看输出 | 默认行高显示成 `1.350000023841858`。 | 边界遗漏：f32 当 f64 打印 | 按 f32 显示。 |
| 6 | lint | 3 处 clippy 意见（匹配分支重复、`as` 转换、函数过长）。 | — | 改写。 |

### 三轮

| 轮 | 视角 | 跑了什么 | 数字 |
|---|---|---|---|
| 1 | 机制通路存活 | 实机 8 个小节；新功能的单元测试 | 实机 119/119。图标：32×32 里 720 个 logo 深色底像素、114 个三股线颜色的像素。标题栏：标签是内容区（1），空白处是标题栏（2），三个按钮是 8、9、20；按下后最大化、还原、最小化、退出，4 项都对。`ut setting set font.size 24`：窗口从 115 列变成 67 列；改背景后窗口中间 12 万像素里约 10.4 万是新颜色；填 500 被拒绝并说了原因，文件里的注释还在 |
| 2 | 静态一致性 | 格式、lint、文档检查、Linux 上的 lint | `cargo fmt --check` 通过；`clippy -D warnings` 整个工作区 0 条（Windows），`ut`、`unifyterm-config`、`unifyterm` 0 条（Linux）；`docs-check` 4 张表一致；`site-check` 8/8（版本 0.2.0）；`scripts-check` 3/3；31 个设置项：结构里的、`KEYS` 里的、README 里的是同一批（单元测试和 `docs-check` 各核对一头） |
| 3 | 边界与退化输入 | 设置库和界面的单元测试 | 227 个单元测试通过（Windows）。其中：文件不存在时读默认值且不建文件；文件有错时拒绝打开并指出错处；值的类型不对、超出范围、整体不成立（选了 provider 没有 model）都不写文件；窗口只有 40×12 时每行不超宽、选中的项在屏幕内；搜索不到时回车不做事；连按两次撤销 |

没有再做"连跑多次比较输出"那一轮：这次没有改会产生随机输出的部分。

### 没有在本机验证的

- macOS 上去掉标题栏后的样子和拖动：只有 CI 的编译和单元测试。
- 设置界面的颜色：本机 shell 里有 `NO_COLOR=1`，截图里是没有颜色的样子；有颜色的样子没看过。
- 窗口重新读设置时，标签页内部给程序回答颜色查询（OSC 10/11）用的那份主题没有换。
## 2026-11-19 · 0.2.0 发布，以及它在真实 Mac 上测到和没测到的

- CI 在 `ca11002` 上三个系统都通过，各 21 步。`v0.2.0` 的发布工作流 4 个任务一次通过；Release 里 9 个文件，每个都和自己的 `.sha256` 一致（不符 0 处）；scoop 清单是 0.2.0。tap 的工作流在 macOS 和 Linux 上各 10 步通过，提交了 `unifyterm 0.2.0`。
- 在那台 Mac 上 `brew upgrade unifyterm`：0.1.1 → `UnifyTerm 0.2.0 (ca11002)`。

在 Mac 上（程序用空环境启动，同访达）：

| 检查 | 结果 |
|---|---|
| `ut setting get font.size` | `14`（文件里写的） |
| `ut setting set font.size 500` | 拒绝，退出码 1，说了范围 |
| `ut setting list` | 31 行 |
| 窗口开着时 `ut setting set font.size 24` | 标签页里的列数从 112 变成 65：改动立即生效 |
| 改完的文件 | 注释还在，`size = 24.0`，`background = "102030"` |

没测到的：**去掉系统标题栏后窗口的样子。** 从 keepane 的 pane 里取不到画面：`screencapture` 回答 `could not create image from display`，读窗口列表得到的是空的。两种设置下标签页都是 30 行 112 列，这个数分不出有没有标题栏。所以红黄绿按钮的位置、标签栏能不能拖动，要有人看屏幕。

做法上的一个失误：升级那一步我等了 240 秒就关掉了 pane，当时没看到结束标记。事后查，升级已经完成，没有中断任何东西；但应该等到标记再关。

## 2026-11-19 · 0.1.1 的三处修复在真实 Mac 上的确认

之前写的是"我没有 Mac，只能靠 CI"。用户有一台 Mac 通过 keepane 的 link 连在开发机上，并允许在上面做完整的测试流程。在那台 Mac 上（macOS 27.0.1，arm64，brew 装的 0.1.1，提交 `7b3962b`）测了三处修复。

做法：用空环境启动 `.app`（`env -i … /usr/bin/open -n …`），程序自己的 PATH 是 `/usr/bin:/bin:/usr/sbin:/sbin`，这就是从访达启动时的情况。数据目录和设置文件放在临时目录里，只结束自己启动的那个进程。

| 修复 | 证据 |
|---|---|
| 登录 shell | 它启动的 shell 是 `/bin/zsh -l`。标签页里只画了提示符；含 `not found` 或 `no such file` 的行 0 条（0.1.0 在这里报 `.zshrc` 第 66 行和 `zoxide`） |
| 从主目录开始 | shell 的当前目录是用户的主目录，不是 `/` |
| 侧栏用登录 shell 找 keepane | `keepane` 在 `/opt/homebrew/bin`，访达的 PATH 里找不到它。打开侧栏 8 秒：日志里关于 agents 的行 0 条。对照：把 `SHELL` 换成一个什么都不回答的程序，日志里出现 1 条 `keepane was not found`。所以找到它靠的是登录 shell，而且这个检查能失败 |

测试自身的问题：第一次没有清空环境，`open` 把调用它的 shell 的 PATH 带给了程序（程序的 PATH 里有 `/opt/homebrew/bin`），那次的结果不能说明问题，重测了。

在那台 Mac 上留下又清掉的东西：两个测试用的 pane（已结束），一个"已保存"的会话（已 `delete-saved`），`/tmp` 里的临时目录（已删，核对剩 0 个）。一个失误：有一条 `send-keys` 发到了用户已有的 pane，内容是空字符串。

没有测的：去掉系统标题栏后的样子（0.2.0，要等它装到那台 Mac 上）。

## 2026-11-19 · 0.1.1：macOS 上从桌面启动的三个问题

用户第一次在 Mac 上手工打开 0.1.0，报告：`.zshrc` 第 66 行找不到 `/share/zsh-syntax-highlighting/…`，`zoxide` 和 `keepane` 找不到命令；追问后确认标签页开在 `/`。

### 定性

根因是同一个假设：**UnifyTerm 自己的启动环境（PATH、当前目录）就是用户的环境。** 从另一个 shell 里启动时成立；从访达、程序坞、开始菜单启动时不成立，而后者才是一个终端的常态（用户的原话："我们就是 term，为什么一定要从 shell 进"）。这是结构缺陷，不是边界遗漏。全仓找出这个假设的 4 处：

| # | 位置 | 表现 | 处理 |
|---|---|---|---|
| 1 | `shell.rs` 的 `command()`：zsh 不带 `-l` 启动 | macOS 上不读 `/etc/zprofile` 和 `~/.zprofile`，PATH 里没有 Homebrew。用户报告的就是这个 | 新增 `ShellStart`（`Login` / `Plain`）；macOS 用 `Login`：zsh 加 `-l` |
| 2 | 同上：bash、fish、PowerShell | 同样没有登录启动 | fish 加 `-l`，PowerShell 加 `-Login`（必须是第一个参数）；bash 带 `--rcfile` 时不能用 `-l`，由钩子读 `/etc/profile` 和 `~/.bash_profile`（或 `.bash_login`、`.profile`） |
| 3 | `session.rs` 的 `shell_command()`：标签页的目录取进程的当前目录 | 访达启动是 `/`；MSI 的开始菜单快捷方式是安装目录（`unifyterm.wxs` 写的 `WorkingDirectory="INSTALLFOLDER"`） | 标签页一律从主目录开始；`--cwd 目录` 指定别的。不再继承启动时的当前目录，也不去猜"这个目录是不是启动器留下的" |
| 4 | `agents.rs` 的 `run()`：用进程自己的 PATH 找 `keepane` | 访达启动时找不到，侧栏是空的 | 找不到时用登录 shell 找一次（`$SHELL -l -c 'command -v 名字'`），结果记住；只接受不含特殊字符的名字 |

第 3 条我先提的方案是"当前目录是 `/` 或程序所在目录时才改用主目录"。用户指出前提反了：不该把从 shell 启动当常态、把桌面启动当例外去识别。改成上表的规则后，那套判断整个不需要。

### 修改会不会引入新问题

| 风险 | 结论 |
|---|---|
| 登录启动后，macOS 的 `/etc/zprofile`（`path_helper`）把系统目录排到 PATH 最前，UnifyTerm 的 `cat`、`grep` 被系统的盖住 | 会。所以 bash、zsh、fish 的钩子和 PowerShell 的启动脚本在启动文件跑完后，把命令目录放回第一位。Linux 上用户的 `.bashrc` 往前加的目录也因此排到了后面：这和 README 里 `commands.builtin` 的说明一致，但和 0.1.0 的实际行为不同，已告诉用户，README 写明用 `commands.system` 选系统的命令 |
| `history.enabled = false` 时没有钩子文件，macOS 上放不回第一位 | 成立，没有修，写进 README 的已知限制 |
| 测试工具都靠"在哪启动就在哪开标签页" | `shot.ps1` 改成总是传 `--cwd 当前目录`，`verify.ps1` 和 `promo.ps1` 经它启动，行为不变。否则实机检查会在用户的主目录里敲命令 |
| Windows 和 Linux 的 shell 启动参数 | 不变：`ShellStart::here()` 只在 macOS 返回 `Login`，单元测试里有断言；原有 12 处测试调用都用 `Plain`，结果不变 |
| 从 shell 里运行 `unifyterm` | 行为变了：开在主目录，不是当前目录。要原来的效果写 `unifyterm --cwd .`。已告诉用户 |
| 用户给了 `shell.args` | 不变：不加登录参数，也不加钩子 |

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 文档对代码 | 新加的环境变量 `UNIFYTERM_LOGIN` 不在 README 的表里，`docs-check` 报出来。 | 它是内部变量，和 `UNIFYTERM_COMMANDS` 同类 | 加进 `docs-check` 的内部变量名单。 |
| 2 | 检查工具（WSL 实测抓到） | 新写的启动文件测试 6 项里错了 4 项：`printf "$say"` 把 `${PATH%%:*}` 里的 `%%` 当成了格式。 | 测试自己的错 | 改成 `printf '%b'`。之后 6/6。 |
| 3 | 检查工具（第 1 次全量验收抓到） | `verify.ps1` 新加的检查里写了 `$home = …`。`$HOME` 是 PowerShell 的只读变量，脚本在那一行停下，后面 5 个小节没跑（30 项通过后中断）。 | 共性：解析器查不出，只在运行时出错。和上一条记录里 `$sha:` 是同一类"能解析但跑不了" | 改名 `$userHome`。`scripts-check` 加一项：给 PowerShell 自己的变量赋值。修之前报 1 处，修之后 0 处；第一版把 `$null = …` 也报了（那是故意丢弃返回值），已排除。 |
| 4 | 文档（自己看出来） | README 里 `$SHELL -l -c …` 写在 PowerShell 的双引号字符串里，`$SHELL` 被当成变量展开成空的。 | 写文档的脚本的错 | 改正，README 里是 `$SHELL`。 |

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 | debug | 210/210 | 112/112，8 个小节都跑完 | `round.ps1` 17/17；Linux 60/60；启动文件 9/9（bash、zsh、fish 各测普通和登录启动 6 项，登录 shell 找程序 3 项）。去掉"放回第一位"，6 项全错；让 bash 忽略登录启动，正好错 1 项。实机：从 `C:\Windows` 启动，标签页在主目录，没有出现 `C:\Windows`；`--cwd` 指定的目录生效；`--cwd` 指向不存在的目录，退出码 2。p95 3.26 ms；历史文件 86745 → 86745 字节 |
| 2 | 静态一致性 | release | 210/210 | 112/112，8 个小节都跑完 | `round.ps1` 17/17；Linux 60/60；启动文件 9/9；Linux 上 `cargo clippy -p unifyterm -D warnings` 通过（Unix 专用的代码在那里才编译）；网页 8/8，其中新的一项核对网页上的版本号等于 `Cargo.toml` 的 0.1.1；脚本检查 3/3；README 4 张表一致；p95 3.24 ms |
| 3 | 可复现性 | — | — | — | 第 1、2 轮的实机输出各 112 行，去掉计时和进程号后有 1 行不同：侧栏在 3 秒里问了几次（6 次和 7 次，允许 4 到 8 次）。这是一个随时钟变的计数，去掉它后 0 处不同。`scripts-check`、`site-check` 各连跑 3 次，Linux 的启动文件测试连跑 2 次，输出都相同；版本号两次相同 |

第 3 轮没有再跑一遍全量测试：它比较的是前两轮的输出。

### 发布

- CI 在 `7b3962b` 上三个系统都通过。macOS 的任务前三次没有分配到运行器（0 步，被取消：`The job was not acquired by Runner of type hosted`），第四次拿到。它跑了 21 步：11 个测试程序共 206 项通过，窗口程序那一个是 121 项（比 Windows 多的 1 项就是 `a_program_is_found_the_way_the_login_shell_finds_it`，它在 macOS 和 Linux 上都通过）；窗口启动并运行了一条命令（回放里有 `smoke-ok`）。
- `v0.1.1` 的发布工作流 4 个任务一次通过。Release 里 9 个安装文件，每个都和自己的 `.sha256` 一致（不符 0 处）；scoop 清单是 0.1.1，哈希和 zip 一致。
- tap 的工作流在 macOS 和 Linux 上各跑 10 步通过，提交了 `unifyterm 0.1.1`；formula 里 3 个 sha256 和 Release 的 3 个 `.sha256` 文件逐个相同。
- 一个流程上的教训：等 CI 的后台重试任务随会话结束被终止，只试了一次，之后约 9 小时没有人重跑。跨会话的等待不能只靠后台任务，回来时要先查一遍远端的状态。
### 没有在本机验证的

- **真实 macOS 上的效果。** 我没有 Mac。登录启动的参数有单元测试，CI 的 macOS 任务会跑；用户自己的 `.zshrc` 能不能正常读完，只能由用户在 0.1.1 上确认。
- `ask_login_shell` 的 Rust 单元测试：WSL 里链接不了窗口程序（缺 xcb、xkbcommon 的库），它第一次运行是在 CI 的 Linux 和 macOS 上。shell 那一侧（`bash -l -c`、`zsh -l -c`、`fish -l -c` 都能找到 profile 加进 PATH 的程序）在 WSL 里测过。
- PowerShell 在 macOS 上的 `-Login`：只有参数顺序的单元测试。
- 侧栏的查找只读 profile 文件（`.zprofile` 等），不读 `.zshrc`。只在 `.zshrc` 里加进 PATH 的目录看不到，README 写了办法。
## 2026-11-18 · 发布前的 CI 修复；产品网页

范围：
- **CI 在三个系统上通过**（提交 `9779500`，Windows、macOS、Ubuntu 24.04）。从改名到这里，CI 一共抓到 6 个本机抓不到的问题，见下表。
- **产品网页** `site/`：静态 HTML、CSS、JavaScript，没有构建步骤，字体、图片、视频都随页面提供。方向是"护照"：每个功能一页，真实截图像证件照一样贴在页上，印章上是一个实测的数字，底部的机读区放安装命令。英文为主，可切换中文；浅色和深色两套。`.github/workflows/pages.yml` 把它发布到 GitHub Pages。
- **`tools/site-check.ps1`**：7 项检查把网页和代码对上（每段文字都有中文、引用的文件都在、不从别的主机加载东西、命令名就是 `ut --list` 的输出、安装命令和 README 逐字相同、没有本机路径和邮箱、首次访问不超过 1500 KB）。已接进 `tools/round.ps1`。
- **`tools/scripts-check.ps1`**：解析仓库里全部 `.ps1`（14 个）、`.sh`（5 个），以及 4 个工作流里 35 个步骤的脚本，按每个步骤实际用的 shell（共 40 次检查）。也接进了 `tools/round.ps1`，一轮验收从 14 项变成 16 项。
- **`tools/promo.ps1 -Stills DIR`**：从真实程序录下网页用的 6 张截图，每张裁到有内容的那几行。
- `DESIGN.md` 和 `.impeccable/design.json`：从做好的网页整理出的设计规则。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | CI（Rust 1.100.0） | 新版 clippy 多了一条 lint `assert_is_empty`，本机 1.98.0 没有。 | 结构缺陷：工具链版本没有固定，CI 和本机用的不是同一个 | `rust-toolchain.toml` 固定 1.98.0。 |
| 2 | CI（macOS） | `macos-14` 这个运行器已经不提供。 | 边界遗漏 | 改用 `macos-latest`。 |
| 3 | CI（Linux） | `typed_text_reaches_the_program` 偶尔失败：它认定某一行就是输入的那一行。 | 测试的假设不成立 | 接受任何一行以 `42` 结尾且不是输入行本身。 |
| 4 | CI（Windows） | WiX 5 要求自动生成 GUID 的组件里只能有一个文件。 | 边界遗漏 | `unifyterm.wxs` 改成一个文件一个组件。 |
| 5 | CI（Windows） | `vendor/conpty/LICENSE` 在被 git 忽略的目录里，CI 上没有这个文件。 | 结构缺陷：通知文件依赖一个不在仓库里的文件 | 许可证文本放到 `third-party/conpty/LICENSE`，`notices.ps1` 从那里读。 |
| 6 | CI（Linux） | linuxdeploy 生成的文件叫 `UnifyTerm-…AppImage`，脚本找的是小写名字。 | 边界遗漏 | `appimage.sh` 取它实际生成的那个文件。 |
| 7 | 网页：看截图 | B612 Mono 把句点和冒号放在字格左边，网址读成 `https: //raw. github…`。 | 共性：所有命令和网址 | 等宽字体换成 Overpass Mono，删掉 B612 Mono 的两个文件。 |
| 8 | 网页：算对比度 | 浅色纸上，青色印章 3.33:1，金色 3.74:1，低于 4.5:1。 | 边界遗漏 | 两个颜色加深，最低变成 5.84:1 和 5.72:1。 |
| 9 | 网页：看截图 | 印章盖在深色截图上看不清；截图下半截是空的。 | 结构缺陷：印章的位置依赖截图的颜色 | 印章放在截图下方的纸上，只压住一个角；截图裁到有内容的行。 |
| 10 | 网页：看截图 | 双栏时，99 个字符的安装命令在单词中间断行（`mai` / `n`）。 | 边界遗漏 | 安装命令改成单栏。 |
| 11 | 网页：量尺寸 | "全部 99 个命令"这个展开按钮只有 21 px 高。 | 边界遗漏 | 加上下内边距。之后 5 种宽度下小于 24 px 的点击目标都是 0。 |
| 12 | 网页：没有 JavaScript | 语言、主题、标签、复制这几个控件点了没反应。 | 边界遗漏 | 没有脚本时不显示它们；页面内容和 4 条安装命令照样完整。 |
| 13 | 发布（第一次打 `v0.1.0`，工作流第一步就停了） | `release.yml` 内嵌的 PowerShell 里写了 `"… on $sha: fix …"`，`$sha:` 被当成带作用域的变量，脚本解析不了。没有生成 Release。 | 共性：同一种写法第三次出现（前两次在 `install.ps1`、`package-manifests.ps1`）。检查有结构缺陷：只解析 `.ps1` 文件，不看工作流里的脚本 | 改成 `${sha}`；全仓再搜这种写法，剩 0 处。新增 `tools/scripts-check.ps1`：修之前报 1 处，修之后 0 处。 |
| 14 | 发布（通读 `release.yml`） | 等 CI 的那一步只看这个提交上最新的一次运行，而最新那次正是标签自己触发的：已经通过的提交也要再等一整遍 CI（上次 56 分钟，期限 60 分钟）；那次运行若被取消，发布就失败。 | 结构缺陷：把"最新一次"当成"这个提交的结论" | 有任何一次通过就算通过；全部结束且没有一次通过才停；期限 90 分钟。CI 不再对标签运行。用真实仓库试了 3 个提交：通过 + 取消 → 通过；只有失败 → 停；没有运行 → 等。 |
| 15 | 发布（通读 `release.yml`） | `gh release create $tag dist/*.zip …` 写在 PowerShell 里，PowerShell 不替程序展开 `*`。`gh` 自己会不会展开没有确认。 | 边界遗漏（未证实的风险，按会出错处理） | 逐个列出文件再传给 `gh`，并核对正好 4 个。 |

检查工具自身的问题：
- 无头 Edge 是图形界面程序，PowerShell 用 `& $edge` 启动它不会等它结束，`--dump-dom` 的输出因此读成空的，两次。改用 `Start-Process -Wait -RedirectStandardOutput`。
- 无头 Edge 的窗口最窄约 500 px：`--window-size=390` 截出来的图是 390 px 宽，排版却是按 500 px 做的，看上去像横向溢出。改成把页面放进 390 px 宽的 iframe 里量。
- 无头 Edge 的虚拟时间不产生画面帧，`IntersectionObserver` 不触发，"印章落下"在那里测不了。改在真实的 Chrome 里测。那个标签页每秒只渲染 2 帧（窗口被挡住），等到有帧之后 9 个印章全部落下。

### 连续三轮干净

第 13 条是在三轮干净之后、打标签时发现的，所以之前那三轮作废，从头再计。下面是修完第 13 到 15 条之后的三轮；CI 在修复提交 `b93e5ff` 上三个系统都通过。

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 | debug | 207/207 | 110/110，8 个小节都跑完 | `round.ps1` 16/16；Linux 60/60；p95 3.24 ms；脚本检查 3/3，它在修之前能抓到第 13 条（1 处），修之后 0 处；等 CI 的判断在 3 个真实提交上结果都对；网页 7/7；历史文件 86745 → 86745 字节 |
| 2 | 静态一致性 | release | 207/207 | 110/110，8 个小节都跑完 | `round.ps1` 16/16；Linux 60/60；p95 3.18 ms；`$名字:` 这种写法在全部 `.ps1` 和工作流里 0 处；4 个工作流 35 个步骤的脚本 40 次检查全部能解析；`release.yml` 依赖的名字和生成它们的脚本一致（3 个压缩包名、dmg 名、AppImage 名、`package-manifests.ps1` 的 3 个参数） |
| 3 | 可复现性 | — | — | — | 第 1、2 轮的实机输出各 110 行，去掉计时和临时目录名里的进程号后 0 处不同；`scripts-check` 和 `site-check` 各连跑 3 次，输出相同；`ut --version` 两次相同 |

第 3 轮没有再跑一遍全量测试：它比较的是前两轮的输出。

作废的那三轮的数字（修第 13 条之前）：release 15/15、debug 15/15，测试 207/207，实机 110/110；网页的数字见下。

网页的测量（在最终的页面上做，第 13 到 15 条没有改网页）：
- 行为：`site-check` 7/7，故意改错 6 处、6 处都被抓到；中文切换改了 53 处，切回后逐字相同；主题来回切换，纸的颜色 `rgb(20, 26, 48)` ↔ `rgb(242, 245, 250)`；4 个标签各自显示自己的命令，左箭头从第一个转到最后一个；剪贴板被拒绝时命令被选中；真实 Chrome 里 9 个印章都落下。
- 尺寸：320、390、768、1440 px（5 种语言和主题的组合），横向溢出 0，小于 24 px 的点击目标 0，4 个字体都加载。
- 对比度：浅色文字最低 5.48:1，印章墨色最低 5.72:1；深色最低 6.58:1。
- 去掉两段脚本后页面完整，脚本才能用的控件不显示。
- 整页截图两次哈希相同（`8E9DD4DC4A90`）；`DESIGN.md` 的 22 个颜色都在 `style.css` 里。
### 之后：0.1.0 发布，网页上线，文案换成用户写的

- `v0.1.0` 在提交 `b93e5ff` 上发布成功：4 个任务都通过，Release 里 9 个安装文件，每个都和自己的 `.sha256` 一致（不符 0 处）；scoop 清单的哈希和 zip 一致。
- `curl … install.sh | sh` 在 WSL 里用真实的 Release 装过（临时的 HOME）：装了 4 个文件，`ut 0.1.0 (b93e5ff, 114 commands)`；再装一次正常。Linux 版窗口程序在 WSL 里起不来（缺 `libxkbcommon-x11`，README 里写了这个依赖）。
- 网页 https://dfine.tech/unifyterm/ ：返回 200，和 `site/index.html` 逐字相同，引用的 18 个文件都返回 200。
- 发布过程中又发现两个问题：
  - Pages 的工作流不能自己开启 Pages（`Resource not accessible by integration`）。我在 `pages.yml` 里写的"`enablement: true` 会自动开启"是错的。由仓库所有者用 `gh api` 开启一次，工作流里去掉这个参数，注释改成事实。
  - `brew audit` 拒绝了 formula：描述 81 个字符，上限 80。改成 76 个字符，tap 里和 `packaging/homebrew/` 里两份一起改。
- 网页文案换成用户自己写的中英文两份（英文粘贴时缺了结尾一段，缺的部分按中文稿补）。结构跟着变了：加了小标题、列表和命令块。有 5 处和程序的实际行为不符，按实际行为改了，并告诉了用户：侧栏显示的是内存不是"记忆"；窗口只显示 Kitty 协议的图片，Sixel 和 iTerm2 是 `ut view` 在别的终端里的输出；macOS 版没有人工用过，不是"没有充分测试"；模型的同意只问一次，不是每次请求都问；MCP 是四个工具，不是四类。
- `brew install newdee/tap/unifyterm`：tap 的工作流在 macOS 和 Linux 上各跑了 10 步，都通过（`brew audit --strict --online`、安装、`brew test`、核对版本号、卸载）。macOS 那个任务第一次没有分配到运行器（GitHub 容量不足，0 步，被取消），重跑后通过。
- 换文案之后的数字：`site-check` 7/7（文字 104 段都有中文；安装命令只查安装那一页的 4 条）；中文切换改了 84 处，切回后逐字相同；4 个标签各自显示自己的命令；320、390、768、1440 px 横向溢出 0；小于 24 px 的点击目标先量出 1 个（新加的仓库链接），加内边距后 0。
### 没有在本机验证的

- MSI 的构建：下载 WiX 被权限系统拒绝，只在 CI 和发布工作流里构建。
- `release.yml` 第一步之后的各步：只有打标签才会运行，本机只能检查语法和它依赖的名字。在 macOS 的 arm64 机器上交叉构建 x86_64、在 Ubuntu 22.04 上构建，这两件事 CI 没有做过。
- 网页在 Safari 和 Firefox 里的样子：只在 Edge（无头）和 Chrome 里看过。`mask`、`color-mix`、`:has()` 这三个 CSS 特性需要 2023 年以后的浏览器。
- 网页的"复制"成功那条路：测试不写用户的剪贴板，只测了剪贴板被拒绝时选中命令。
- 上一条记录里"没有在本机验证的"各项仍然成立。
## 2026-11-18 · 改名为 UnifyTerm；scoop、brew、curl 安装；宣传视频

本条之前的记录都用旧名 uni-term，保持原样不改写。

范围：
- **改名**：uni-term → UnifyTerm。给人看的地方（窗口标题、提示文字、安装器、开始菜单、`.desktop`、`.app`、winget、文档正文）写 `UnifyTerm`；给机器用的地方（crate、可执行文件、目录、`TERM_PROGRAM`、MCP 服务名、skill 名、socket 名）写全小写 `unifyterm`。内部库改为 `unifyterm-history`、`unifyterm-assist`；环境变量 `UNI_TERM_*` 改为 `UNIFYTERM_*`。命令名 `ut` 保留。
- **新 logo**：三股线（三个平台）汇成提示符 `>`，后面是光标。`docs/brand/`、`packaging/icons/`。
- **安装方式**（与 keepane 相同的结构，并加上一键脚本）：
  - `brew install newdee/tap/unifyterm`：`packaging/homebrew/` 里是要放进 `newdee/homebrew-tap` 的 formula、跟版本脚本和测试工作流。
  - `scoop install <raw 地址>`：`packaging/scoop/unifyterm.json`，发布时由工作流填入版本和哈希并提交回 `main`。
  - `curl -fsSL …/install.sh | sh`（Linux、macOS）和 `irm …/install.ps1 | iex`（Windows）：下载最新版本，校验 SHA-256，只为当前用户安装，不需要管理员或 root。
  - `.github/workflows/release.yml`：打 `v*` 标签后，等 CI 通过，构建全部安装包，创建 Release，更新清单。
- **宣传视频**：`tools/promo.ps1` 用真实运行画面逐帧录制，生成 `docs/media/unifyterm-promo.mp4`（46 秒）和 `.gif`（960×540，2.4 MB），放在 README 顶部。

旧数据目录 `%LOCALAPPDATA%\uni-term` 里只有会自动重建的命令链接、shell 钩子和日志，没有历史库和配置，所以没有写迁移代码。改名后它不再被使用，删不删由用户决定。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 机制通路（实测抓到） | `install.ps1` 根本无法解析：字符串 `"…running from $dir: close it first"` 里，PowerShell 把 `$dir:` 当成带作用域前缀的变量。 | 共性：同一种写法 | 改成 `${dir}`。用解析器检查全部 10 个 PowerShell 脚本，又发现 `package-manifests.ps1` 里的 `$Version:`，一并修掉。之后 10/10 解析通过。 |
| 2 | 静态一致性 | 机械替换后，有的地方大小写不对：`actions!(UnifyTerm, …)` 是标识符，应为小写；skill 的 `name:` 和 `TERM_PROGRAM=` 被改成 UnifyTerm，应为小写；版本测试和两条实机检查还在找小写的旧格式。 | 替换规则的边界 | 逐处改正；第 2 轮用脚本核对 11 个机器名都是 `unifyterm`、8 个显示名都是 `UnifyTerm`。 |
| 3 | 隐私（看视频时发现） | 第一版宣传视频里，提示符和输入的路径都是 `C:/Users/<用户名>/Documents/…`，会把用户的 Windows 用户名和目录结构公开。 | 隐私缺陷 | 演示目录用 `subst` 挂成一个单独的盘符，提示符只显示 `U:/`；演示用的 git 仓库作者为 `demo <demo@example.com>`。 |
| 4 | 内容（看视频时发现） | 第一版视频：字太小；历史一幕被长输出占满，候选列表没拍到；AI 解释是假模型的占位文字 "part N"。 | 演示质量 | 字号 20；预先跑输出短的命令；给假模型加 `-Meanings` 参数（不传时行为不变，实机检查不受影响），返回真实的解释。逐帧检查过：候选列表、Ctrl-N 高亮、Enter 填入、运行，都拍到了。 |

检查工具自身的问题：
- PowerShell 的 `-ne` 和 `Compare-Object` 默认不区分大小写：改大小写的那一步一度"改了 0 行"，金样对照的差异也一度显示为 0。改用 `-cne` 和 `-CaseSensitive`。
- 用 `Start-Process` 启动一轮验收收不到完成通知；没有中途杀掉它（上一次中途杀掉留下了坏的编译产物），而是另起一个等待结果文件的后台任务。
- 静态检查脚本里在 PowerShell 字符串中写了 bash 的 `\"`。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 207/207 | 110/110，8 个小节都跑完 | `install.ps1`：安装、覆盖更新、哈希不符时拒绝，PATH 和开始菜单未被改动；`install.sh`（dash）：安装、菜单项、图标、更新、哈希不符时拒绝；Windows 写的历史库在 Linux 上读出 4 条，相同；历史文件 87347 → 87347 字节 |
| 2 | 静态一致性 | release | 207/207 | 110/110，8 个小节都跑完 | 旧名字残留 0 处（109 个文件），文件名 0 处；机器名 11 个都是小写 unifyterm（scoop 的 `unifyterm.exe` 按 scoop 的要求带扩展名）；显示名 8/8 为 UnifyTerm；PowerShell 脚本 10/10 解析通过；sh 和 bash 脚本 4/4 通过 `-n`；scoop 清单是合法 JSON；工作流引用的 6 个文件都在 |
| 3 | 可复现性 | release | — | — | 通知文件生成两次哈希相同；`install.ps1` 装两次，7 个文件逐字节相同；版本号两次相同；第 1、2 轮实机输出 108 行 0 处不同 |

### 没有在本机验证的

- formula 的 Ruby 语法：WSL 里没有 ruby，由 tap 仓库 CI 的 `brew audit` 检查。（2026-11-18 发布后已由 tap 的 CI 在 macOS 和 Linux 上验证，见上一条记录。）
- `install.ps1` 修改 PATH 和建开始菜单快捷方式这两步：会改用户的配置，测试时关掉了，发布后按 `docs/release.md` 第 2 步验证。
- `install.sh` 用的是代替 `unifyterm` 的小脚本（本机链接不了 Linux 版 GUI），`ut` 是真的。
- scoop 安装：会改用户的 scoop 环境，发布后验证。

## 2026-11-18 · M7 视频、安装包、跨平台、发布准备

范围：
- `crates/ut/src/video.rs`：`ut view` 播放视频。ffprobe 取尺寸和帧率，ffmpeg 把帧解成 rgb24 送进管道，帧率最高 30。kitty 终端里每帧用同一个图片编号原地替换；其他终端用半块、盲文或 ASCII 文字重画。按时间戳定速，跟不上就丢帧。`q` 或 Ctrl-C 停止，恢复终端模式和光标，结束 ffmpeg。输出不是终端时只给第一帧。没有声音。
- 版本号带 git 提交：`uni-term 0.1.0 (c5a6513)`、`ut 0.1.0 (c5a6513, 99 commands)`。两个构建脚本共用 `build/commit.rs`。
- `LICENSE`（MIT）；`THIRD-PARTY-NOTICES`：917 个包、ConPTY 的许可证原文，由 `tools/notices.ps1`（cargo-about）生成；`about.toml` 列出允许的许可证。
- 打包：`packaging/windows/uni-term.wxs`（WiX v4/v5）和 winget 清单；`.deb` 配置（`crates/uni-term/Cargo.toml`）、`.desktop`、AppImage 脚本；macOS 的 `.app`/`.dmg` 脚本、`Info.plist`、Homebrew cask；图标（SVG、PNG、ICO）。
- `.github/workflows/ci.yml`：Windows、macOS、Linux 三个平台的格式、lint、测试、release 构建、许可证检查、窗口冒烟、打包、上传产物。
- `README.md`（安装、快捷键、配置项、环境变量、命令、数据位置、已知限制）；`docs/release.md`（发布清单）；`tools/release.ps1`（填 winget 和 cask 的地址、哈希、ProductCode）。
- `third-party/xattr-0.2.3`：改了一行的副本（见问题 2）。
- 检查：`verify.ps1` 的 graphics 一节加 3 项视频检查；`round.ps1` 加 3 项：Windows 写的历史库在 Linux 上读、README 与代码一致（`tools/docs-check.ps1`）、通知文件是最新的。

### 第 0 步：核实的事实

| 项目 | 结论 |
|---|---|
| ffmpeg 解码到管道 | 可以。ffmpeg 8.1.1 输出 20 帧 64×64 rgb24，颜色误差在 yuv 转换的 ±2 以内。 |
| WSLg 里运行 Linux 版 GUI | **不行。** WSL 里没有 `libxkbcommon-x11`，开发头文件也没有，sudo 要密码。Linux 版 GUI 改由 CI 构建和冒烟（apt 装开发包、xvfb、lavapipe）。 |
| 打包工具 | cargo-wix 能装，但 WiX 3 二进制的下载被权限系统拒绝，而且 WiX 3 已停止维护。改用 WiX v4/v5 的 `.wxs`，由 CI 用 `dotnet tool install wix` 构建。cargo-deb 在 CI 上安装。 |
| 许可证 | 917 个包全部在允许列表内。MPL-2.0 的 2 个（dwrote、option-ext）未修改，通知文件里写明源码地址。"Apache-2.0 OR GPL-2.0-only"、"…OR LGPL-2.1-or-later" 选择 Apache 或 MIT。没有与 MIT 发布冲突的许可证。 |

### 与 plan.md 不同的地方

| plan 写的 | 实际做法 | 原因 |
|---|---|---|
| 视频夹具 2 秒，0.5 秒和 1.5 秒截图 | 4 秒（红 2 秒、蓝 2 秒），1 秒和 3 秒截图 | 给 ut 和 ffprobe 的启动留出余量，截图点离颜色切换点各 1 秒。 |
| MSI 用 cargo-wix | WiX v4/v5 的 `.wxs`，`wix build` | WiX 3 停止维护；本机下载 WiX 被拒绝。 |
| 在干净的 Windows 里安装、卸载 MSI；在 WSL 干净发行版里 `dpkg -i` | 未做，列入 `docs/release.md` 第 2 步 | 本机没有 WiX，生成不了 MSI；`dpkg -i` 要 sudo。CI 生成包以后由用户验证。 |
| 把 Windows 的 `config.toml` 拷到 Linux 验证 | 只验证了历史库；配置的解析由 CI 在 Linux 上跑 uni-term 的测试覆盖 | uni-term 在本机 WSL 里链接不了（缺 libxkbcommon-x11）。 |
| 本地先用 `act` 跑 CI | `act --list` 只解析了工作流文件；Windows 冒烟一步在本机照原样跑通 | act 要 Docker 和 Linux 镜像，跑不了 Windows 和 macOS 的任务。 |

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 第 0 步 | GPUI 0.2.2 → `gpui_http_client` → `zed-async-tar` → xattr 0.2.3，它在 Linux 上用 `libc::ENOATTR`，而 libc 0.2.190 起 Linux 上没有这个常量：uni-term 在 Linux 上编译不过。libc 不能退版本（mio 1.2.5 要求 ≥ 0.2.190）。 | 依赖的结构问题（plan 风险一节预计到的"GPUI 不再更新"） | `[patch.crates-io]` 指向仓库内的 xattr 0.2.3 副本，只改一行：Linux 和 Android 上用 `ENODATA`（同一个值）。说明在 `third-party/xattr-0.2.3/UNI-TERM-CHANGES.md`，写明解除条件。之后 Linux 上编译通过，只剩链接缺系统库。 |
| 2 | 代码正确性 | ConPTY 在程序结束后还会异步画出它最后的输出，而 waiter 线程一看到程序结束就报告"结束"，标签页随即关闭，最后的输出可能丢失。第一次冒烟测试的原始日志在 `smoke-ok` 的 `sm` 处截断（53 字节）。 | 结构缺陷：两个线程没有先后保证，所有消费方都假设"结束报告在全部输出之后" | waiter 等程序结束后，再等 reader 读到 EOF 或输出静默 100 ms（最多 1 秒），然后才报告结束。修复后冒烟 140 次 0 次丢失。**证据有限**：撤掉修复后热启动 80 次也没有复现，只有那一次冷启动的截断；保留修复是因为它从结构上保证顺序，代价是关标签页最多晚 100 ms。 |
| 3 | 边界输入（review） | 视频的文字模式里，预留的行数用公式算，每帧实际的行数由解码高度决定，取整不同：braille 模式下实际可能比预留多 1 行（例：10 列、100×29 的视频，预留 1 行，实际 2 行），在屏幕底部会滚动，帧位置漂移。 | 边界遗漏 | 文字模式的行数直接从帧高度算（half/ascii：高度/2；braille：⌈高度/4⌉）。新测试对 4 种尺寸 × 3 种模式核对"预留行数 = 实际行数"；换回旧公式时它在 braille、10 列、100×29 上失败。 |
| 4 | 文档一致性（review） | README 有 7 处不准：命令数（写成 6 + 90）；"帮助在指定模型前关闭"（本地纠正一直开着）；winget 和 brew 写得像已经能装；`.deb` 文件名缺 `-1`；"Cmd 代替 Ctrl-Shift"（Ctrl-Shift-A 对应 Cmd-Shift-A）；点击卡片失败会复制位置没写；"发送给模型的内容"漏了"最近 5 条命令"。另外第一稿还有 Rust 版本（1.92，应为 1.93）、macOS 命令数、PowerShell 版本、keepane 链接 4 处，在核实时改掉。 | 文档与事实不符 | 逐句对照代码改正；发送内容改为照抄界面里征求同意时显示的原文。`tools/docs-check.ps1` 自动核对配置项、快捷键、环境变量三张表（删掉一行或编造一个键，它都会报错）。 |
| 5 | 检查自身 | `ut jq` 和 `ut view` 读 `NO_COLOR`，`ut jq` 读 `JQ_COLORS`，README 没提。 | 文档缺口 | README 加一句；检查脚本单独核对这两个通用变量。 |
| 6 | **可复现性（第 3 轮抓到）** | 两轮实机输出比较时，"侧栏显示 3 秒内查询了几次"一行不同（6 和 7）。这个数取决于墙钟时间，本来就会浮动，两次都在允许范围（4 到 8）内。问题在比较脚本：它排除了内存数字，却没有排除这一类计时数字。 | 检查脚本的结构缺陷（与 CLAUDE.md 里记的"把墙钟时间放进对照表"同类） | 比较时，计时类的行（内存、轮询次数）只比较判定结果，不比较数字。verify.ps1 里受墙钟影响的数字共 3 处，全部处理。 |

检查工具自身的问题：
- 用 `$r = & uni-term.exe --replay` 读 release 版的输出，拿到 0 行：release 版是窗口程序，PowerShell 不等它结束。这让我一度以为"10 次冒烟 10 次丢输出"，实际是判断方法的错。改成 `verify.ps1` 一直在用的 `Start-Process -Wait -RedirectStandardOutput`，CI 的冒烟一步也改了。
- 停掉一轮时 cargo 正在编译，留下损坏的增量产物，下一轮链接失败（LNK2001）。`cargo clean -p ut` 后恢复。
- `wsl.exe` 传参会弄乱引号，WSL 的提示行是带 NUL 的 UTF-16：脚本一律写成文件再运行，比较时只取符合格式的行。
- `Get-ChildItem README.md -Recurse` 会找到子目录里的同名文件，误报了 xattr 自己的文档地址。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 207/207 | 110/110，8 个小节都跑完 | 视频第 1 秒 #dc2727（夹具红 #dc2828）、第 3 秒 #264eda（夹具蓝 #2850dc）；按 q 后 0.9 秒内回到提示符，ffmpeg 残留 0；没有 ffmpeg 时退出码 1；Windows 写的历史库在 Linux 上读出 4 条，逐字节相同；README 4 张表一致；p95 3.31 ms；Linux 60/60；历史文件 87347 → 87347 字节 |
| 2 | 静态一致性 | release | 207/207 | 110/110，8 个小节都跑完 | 打包文件、脚本、CI 引用的 16 个文件全部存在；5 处版本号一致（0.1.0）；`OWNER` 占位 4 处，发布清单写明要替换；xattr 补丁的说明和许可证都在；ConPTY 许可证在通知文件里；非测试代码 `unwrap` 0、`allow` 0；`creation_flags` 1 处 |
| 3 | 可复现性 | release | — | — | 通知文件生成两次哈希相同（git 无改动）；视频第一帧经管道 3 次逐字节相同；窗口内视频 3 次在 1 秒和 3 秒的颜色相同；两个版本号两次相同；第 1、2 轮实机输出 108 行 0 处不同（计时类数字只比较判定） |

### 需要用户的

- 推送到远程仓库并启用 CI；macOS 的构建、测试和窗口冒烟只能在 CI 上跑。
- 把文件里的 `OWNER` 换成真实的账号（4 处）。
- MSI 在本机生成需要 WiX：允许下载 WiX，或只在 CI 上生成。
- 在干净环境里安装和卸载 MSI、`.deb`（`docs/release.md` 第 2 步）。
- 签名（Windows 代码签名证书、Apple Developer ID）和公证。
- 提交 winget 清单和 Homebrew cask；GitHub Release。
- 本机验证 Linux 版 GUI 需要 `sudo apt install libxkbcommon-x11-0 libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libvulkan-dev libfontconfig-dev`。
- `LICENSE` 的版权方写的是 "the uni-term authors"，请确认是否改成你的名字或组织。

### 已知限制

- 视频没有声音；需要安装 ffmpeg。
- stdin 不是终端时（被重定向），播放中按 Ctrl-C 会直接结束 ut，光标可能停在隐藏状态。
- `tools/release.ps1` 没有实测过：它需要 CI 生成的 MSI 和 dmg。
- MSI、`.deb`、AppImage、`.dmg` 的构建步骤只写在 CI 里，本机没有生成过。

## 2026-11-18 · M6 agent 侧栏、`ut mcp`、skill

范围：
- `crates/uni-term`：
  - `agents.rs`：读取 `keepane list-agents -J` 的输出；未知字段忽略，缺少的字段取空值。运行命令时无窗口，最多 1 秒，超时就停掉。同一个问题 1 分钟最多写 1 次日志。
  - 侧栏（Ctrl-Shift-A，macOS 上是 Cmd-Shift-A）：每个 agent 一张卡片，显示 agent 和模型、所在窗格、费用、上下文占比、CPU、内存、轮数。点击卡片运行 `agents.focus`（默认 `keepane focus-pane %N`）；失败时把窗格位置复制到剪贴板。
  - `[agents]` 配置 4 项：`sidebar`、`poll_ms`、`command`、`focus`。
  - `shell::no_window`：无窗口启动子进程，原来分散在 2 处，现在 3 个调用方共用。
- `crates/ut`：
  - `ut mcp`：stdin/stdout 上的 JSON-RPC，4 个工具（`history_search`、`history_recent`、`list_commands`、`command_help`），协议版本 2025-06-18、2025-03-26、2024-11-05。历史库只读打开；库不存在时返回空列表，不创建文件。不提供运行命令的工具。
  - `ut skill`：打印 skill 文件；`ut skill --install 目录` 写入 `目录/uni-term/SKILL.md`。不自动写任何 agent 的配置目录。
- `skills/uni-term/SKILL.md`。
- `tools/verify.ps1` 新增 `agents` 一节，13 项。

### 与 plan.md 不同的地方

| plan 写的 | 实际做法 | 原因 |
|---|---|---|
| 夹具取自测试 keepane 服务里 2 个窗格的 `list-agents -J` 输出 | 夹具按真实输出的字段手写，数值虚构 | `list-agents` 只列出运行着 agent 的窗格。测试服务里没有 agent，输出是 `[]`。为了测试去启动真的 Claude Code，既花钱又需要登录。 |
| 侧栏固定运行 `keepane list-agents -J` | 新增配置 `agents.command` 和 `agents.focus` | 实机检查可以换成读夹具的命令；用户用自定义 socket 时也能改。 |
| 当前标签页运行 keepane 时切换窗格，否则复制 | 先运行 `focus-pane`，失败才复制 | `focus-pane` 会把所有已连接的客户端切到那个窗格并带到前台。keepane 在别的终端窗口里运行时，这样也能直接跳过去。 |
| 真实 agent 检查要先注册 MCP，会改用户的 Claude Code 配置 | 用 `claude -p --mcp-config 文件 --strict-mcp-config`，只对这一次会话有效 | 不改任何配置。数据目录是临时目录，里面只有 2 条虚构命令。 |

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 代码正确性（测试抓到） | 命令超时后进程被停掉了，但它启动的子进程还持有输出管道，读管道的线程一直等到子进程自己结束（实测 3 秒，超时设定为 1 秒）。 | 边界遗漏；同一个假设"进程结束，管道就关闭"在正常退出路径上也不成立 | 读管道的结果按同一个截止时间收取，两条路径都覆盖。新增测试：命令立即退出，但留下一个持有管道的后台进程，结果也是"超时"。 |
| 2 | 逻辑正确（review） | 点击卡片运行的 `focus` 命令没有超时，卡住就永远占着一个后台线程。`ask` 有超时，两个函数各写了一套启动子进程的代码。 | 结构缺陷：两份实现，健壮程度不同 | 收敛成一个带超时的 `run`，`ask` 和 `focus` 共用。新增测试：卡住的 focus 命令在超时后报错。 |
| 3 | 边界输入（review） | 侧栏关闭再打开，第一次查询返回之前仍显示上一次的列表。 | 边界遗漏 | 打开时清空，先显示 "Asking keepane…"。 |
| 4 | 机制通路（测试抓到） | `command_help` 对 `test` 返回空：按 POSIX，`test --help` 什么都不打印。 | 个性 | 改取 `[ --help`，两者是同一个命令。99 个命令全部拿到帮助（有测试）。 |
| 5 | 静态一致性（review） | `mcp.rs` 里一条走不到的分支写死了 20，没有用常量。 | 个性 | 改掉。全仓搜索同类写法，0 处。 |
| 6 | 共性（实现前） | "无窗口启动子进程"在 `helper.rs`、`shell.rs` 各写了一遍，侧栏会是第 3 处。 | 结构缺陷 | 收敛为 `shell::no_window`。非测试代码里的 `creation_flags` 只剩 1 处。 |
| 7 | 检查自身（review） | "没有 keepane 服务时只记录一次"的检查用默认 2 秒间隔，3 秒内只问了约 2 次，节流几乎没有被考验；说明里还写着"每秒两次"。 | 检查缺口 | 改为 500 ms 间隔：3 秒内问 6 次，日志只能有 1 行。 |
| 8 | **可复现性（第 3 轮抓到）** | 两轮实机检查里，测试 keepane 服务的窗格数一次是 4、一次是 1（应为 2）。原因有两个：(a) keepane 停止服务时会保存会话，下次恢复，我的测试在测试 socket 上留下了 3 个已保存会话；(b) 无尺寸的分离会话太小，`split-window` 失败。另外，keepane 为测试 socket 上的每个 PowerShell 窗格都复制了一份用户的 PSReadLine 历史，共 43 份，留在 `%LOCALAPPDATA%\keepane\sessions-uni-term-test`。 | 检查脚本的结构缺陷：没有确认测试环境准备成功，也没有清理到位 | 清理：逐个关闭会话、删除已保存记录，再删掉测试 socket 的目录。用户默认 socket 的会话没有动过，用户的历史文件仍是 87347 字节。检查改为：开始前清空；会话带尺寸；断言窗格正好 2 个；结束后检查目录没有残留。 |

检查工具自身的问题：
- `cmd /c echo` 会吃掉 JSON 里的引号，测试改为让 `findstr`/`cat` 直接读文件。
- 我在 PowerShell 双引号字符串里写了 `` `a ``，被转成了响铃字符，写进了 Rust 注释（clippy 抓到）。修后全仓 0 个。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 198/198 | 107/107，8 个小节都跑完 | 侧栏隐藏 6 秒运行 0 次，显示 3 秒（500 ms 间隔）运行 7 次；没有服务时 3 秒问 6 次只记 1 行日志；点击后键盘仍进终端；测试 keepane 2 个窗格、结束后无残留；p95 3.27 ms；Linux 53/53；历史文件 87347 → 87347 字节 |
| 2 | 静态一致性 | release | 198/198 | 107/107，8 个小节都跑完 | 30 个配置项全部被读取、全部有实机检查设置它；MCP 工具在文档、`tools/list`、应答三处一致（4 个）；skill 文件的命令数与 `ut --version` 一致，`ut skill` 输出与文件逐字节相同；`creation_flags` 只剩 1 处；非测试代码 `unwrap` 0、`allow` 0 |
| 3 | 可复现性 | release | — | — | 同样的 6 条 MCP 请求跑 3 次，输出哈希相同；侧栏截图 3 次，两两 0 像素差异；`ut skill` 两次相同；第 1、2 轮实机输出 104 行 0 处不同 |

### 额外的验证

- **真实 agent**：Claude Code（claude-haiku-5-5）通过 `ut mcp` 的 `history_search` 查询 "deploy"，回答 `echo deploy-staging-5520`，正确。
- **真实 keepane 数据**（只读）：默认 socket 上 `keepane list-agents -J` 返回 3 个 agent，侧栏显示 3 张卡片。记录里只有数字，没有内容。

### 已知限制

- 侧栏没有在"测试服务里有真 agent"的条件下自动检查过：卡片的检查用虚构夹具，真实数据只做了一次只读的手工核对。
- 命令的错误输出不是 UTF-8 时（例如 cmd 的中文提示），侧栏里的那行字会是乱码。keepane 自己输出 UTF-8，不受影响。
- `ut mcp` 不支持 JSON-RPC 批量请求（2025-03-26 版允许，2025-06-18 版已去掉）。
- 侧栏宽度固定为 300 像素。
- 把 `ut mcp` 注册进用户自己的 Claude Code（`claude mcp add uni-term -- ut mcp`）需要用户来做。

## 2026-11-18 · M5 图片与 markdown

范围：
- `crates/uni-term`：
  - `graphics.rs`：kitty graphics 协议。支持 `a=t/T/p/d/q`，`f=100/32/24`，`t=d`，分块传输 `m`，`c`/`r`/`C`/`U`/`q`。单张图片上限 64 MiB，合计 256 MiB，超出时先删最久没用到的。
  - 图片用 Unicode 占位字符 U+10EEEE 放进网格，所以随文字滚动、清屏时一起消失。行号和列号用 kitty 的 297 个变音符号表示。
  - `marks.rs` 识别 APC 序列。`frame.rs` 找出图片区域；占位格子不画文字。
  - `terminal.rs` 用 GPU 画图片，裁剪到可见的格子；纹理按显示尺寸缩放。
- `crates/ut`：
  - `ut view`：kitty → iTerm2 → sixel → 半块 `▀` → 盲文 → ASCII，自动选择；`--mode`、`--width`、`--verbose`。
  - `ut md`：markdown 渲染成带样式的文字；表格按显示宽度对齐，中文按 2 列计；链接用 OSC 8；不是终端时输出纯文本。
  - 金样 `tests/golden/pictures.txt`，Windows 和 Linux 共用。
- `tools/verify.ps1` 新增 `graphics` 一节，10 项；`tools/shot.ps1` 新增 `{MEM:name}`。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 机制通路（实机检查抓到） | 30 张 2048×2048 的图片显示在 4 列宽的格子里，进程内存多了 533 MiB，超过上限（256 + 100）。原因：每张图都按原尺寸做了 GPU 纹理，图片库的上限管不到纹理。 | 结构缺陷：纹理尺寸跟原图走，不跟显示尺寸走 | 纹理按显示尺寸（格数 × 格子像素）缩放；尺寸变了就重做。修后多 262 MiB。 |
| 2 | 边界输入（review 抓到） | 图片的右边缘碰到屏幕最后一列时，第 2 行起向左偏一列。原因：每行写完后用"左移 N 列"回到行首；光标停在最后一列等待换行时，少移一列。 | 边界遗漏 | 改为"下移一行、移到第 S 列"（CHA），不依赖光标停在哪里。加了一条测试；把修复临时换回旧写法，这条测试会失败。 |
| 3 | 静态一致性 | 新测试里有一个多余的 `format!`，clippy 报错。这次修改后只跑了测试，没跑 clippy。 | 个性 | 改成字节字面量。 |
| 4 | 可复现性（第 3 轮抓到） | 两轮实机检查的输出有 4 行不同：四个色块的像素数顺序不同。原因：`verify.ps1` 用普通哈希表存色块，遍历顺序每次运行都可能变。 | 检查脚本的结构缺陷 | 改用有序表，输出里写明颜色名。全脚本没有别的地方遍历普通哈希表并输出（0 处）。 |
| 5 | 静态一致性（对照 plan.md） | plan.md 的 M5 验证清单里有 3 项没做到：图片按行移动的距离没验证（只验证了滚出屏幕）；Windows Terminal 自动选 sixel 没测；可复现性只截了 2 次图（要求 3 次）。 | 检查缺口 | 补上：屏幕满时输出 3 行，图片上移 76 px = 4 行 × 19 px；在 Windows Terminal 里 `--verbose` 报告选了 sixel；截图 3 次。 |
| 6 | 单元测试 | 夹具角上的像素在白色对角线上，测试对它的颜色假设错误；滚动测试滚的行数不够。 | 测试自身的错误 | 改为检查四个色块的颜色；滚够行数。 |

检查工具自身的问题：
- 窗口变小后，颜色计数越出截图边界，脚本报错（已限制在截图内）。
- 检查脚本里我自己的函数 `H` 被 PowerShell 的内置别名 `H`（`Get-History`）遮住。M3 时也出过同类错误（`History`）。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 186/186 | 95/95，7 个小节都跑完 | p95 3.17 ms；99/99 个命令启动；Linux 46/46；bash、zsh、fish 标记齐全；GNU grep 104/104；历史文件 87347 → 87347 字节；图片显示时多用内存 261 MiB（上限 356） |
| 2 | 静态一致性 | release | 186/186 | 95/95，7 个小节都跑完 | 文档表里的 13 个协议键全部被代码读取；6 种显示方式都有名字、都在 `--help` 里；变音符号表 297 行；非测试代码 `unwrap` 0、`allow` 0；`unsafe` 5 处全部带 SAFETY；`image` 库只有 1 个版本；Linux 上金样对照 3/3；plan 的 9 项实机检查都在 |
| 3 | 可复现性 | release | 金样对照连跑 3 次都通过 | — | kitty、sixel、iTerm2 输出各跑两次逐字节相同；同一张图截图 3 次，两两 0 像素差异（容差 2/255）；第 1、2 轮的实机输出 92 行 0 处不同 |

### 已知限制

- **image.nvim 没有验证。** 需要在用户的 nvim 里装插件，属于手工检查，留给用户。
- 只支持 kitty 协议的 Unicode 占位方式（`U=1`，以及我们自己的 `a=T` 放置）。不支持按像素坐标放置、z 轴层次和动画帧。
- uni-term 只解析 kitty 协议，不解析 sixel 和 iTerm2 协议。`ut view` 在 uni-term 里用 kitty。
- 纹理按显示尺寸缩放。同一张图在很多个不同尺寸的位置显示时，只保留最后一个尺寸的纹理。
- 第 5 项实机检查用了 30 张 16 MiB 的图（合计 480 MiB，超过 256 MiB 上限），不是 plan 里写的 100 张：30 张已经越过上限，再多只会让检查更慢。

## 2026-11-18 · M4 AI：建议、纠正、解释

范围：
- `crates/assist`（新库 `uni-assist`）：
  - `Provider` 接口。Anthropic Messages API 用原始 HTTP（`2026-10-21`，结构化输出，Fable 5.1/5.2、Opus 5/5.5、Sonnet 5.5 自动带 `fallbacks: "default"`）；另有 OpenAI 兼容接口，给本地模型等非 Claude 后端用。
  - 建议、纠正、解释三个功能，各自校验答案。
  - 本地纠正：OSA 编辑距离。
  - `clean()`：脱敏，并把用户主目录换成 `~`。
- `crates/history`：`redact()`，与入库过滤共用同一组规则。
- `crates/uni-term`：
  - `helper.rs`：后端、首次确认、在 PATH 里找程序名。
  - `[ai]` 配置 7 项。
  - 界面：灰色建议、纠正弹窗、解释弹窗（Ctrl-Shift-E）、首次确认弹窗。
- `tools/fake-model.ps1`：本机的假模型服务。`tools/verify.ps1` 新增 `ai` 一节，共 11 项。
- `demo/index.html`：快捷键和按键行为与实现一致；路径改用 `/`。

默认不启用任何后端。没有后端时，只有本地纠正。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 正确性（测试抓到） | 脱敏时按规则依次替换：`Authorization: Bearer <token>` 先被规则 1 换掉了 "Bearer"，规则 3 就再也找不到 token，token 原样发了出去。 | 结构缺陷：结果取决于规则的顺序 | 所有规则都在原文上找出匹配区间，合并后一次替换。 |
| 2 | 界面 | 确认框的说明被截断（"...for a command that was"）：用户看不全会发送什么，就被要求同意。 | 边界遗漏（所有弹窗共用一个绘制函数） | 按显示宽度折行，中文按 2 列计；有 6 条测试。 |
| 3 | 代码正确性 | 纠正和建议的错误被悄悄吞掉：密钥错了也没有任何记录。 | 共性（两条路径） | 写进日志。实机检查：用一个错的密钥，日志里出现 "suggestion: ... 401 ... invalid x-api-key"。 |
| 4 | 代码正确性 | `ut <命令> --help` 在界面线程上同步运行，每次按 Ctrl-Shift-E 窗口都卡一下。 | 结构缺陷：放错了线程 | 改为在请求所在的后台线程里运行。 |
| 5 | 一致性 | `ai.suggest`、`ai.explain`、`theme.foreground` 没有任何实机检查会去设置它们。`theme.foreground` 是 M1 起的缺口：之前的统计只查"单词出现过"。 | 检查缺口 | 补上检查。统计改为查 "`名字 =`"。 |
| 6 | 一致性 | `explain = false` 时提示 "No model is set"，与事实不符。 | 边界遗漏 | 两种情况分开说明。 |
| 7 | **验收脚本** | 有一次第 2 轮的实机检查只有 74 项（应为 85 项），`ai` 一节整个缺失，可是 `round.ps1` 照样报告通过：它只数 PASS 和 FAIL 的行数，并且丢掉了 `verify.ps1` 的错误输出。缺失的原因已无从查起，之后也没有再出现。 | 结构缺陷：没有确认检查脚本完整跑完 | 保存完整输出，包括错误流；要求最后一行是 `0 failed` 且 6 个小节都在，否则不通过。 |
| 8 | demo | 选中候选后，demo 按 Enter 会运行命令；Tab 在没有选中时会取第一条；解释键是 Ctrl-E；路径用 `\`。 | 与实现不一致 | 改为与实现一致；在 browse 里验证：Enter 填入后输出 0 条，再按 Enter 输出 2 条，控制台报错 0 条。 |

检查工具自身的问题：第 3 轮对比两轮数字时，临时目录名里的进程号（`uni-term-verify-<PID>`）让 8 行看起来不同；去掉进程号后 83 行 0 处不同。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 165/165 | 85/85，6 个小节都跑完 | p95 3.21 ms；99/99 个命令启动；Linux 36/36；bash、zsh、fish 各 8/8 标记；GNU grep 104/104；历史文件 87347 → 87347 字节 |
| 2 | 静态一致性 | release | 165/165 | 85/85，6 个小节都跑完 | 26 个配置项全部被读取、全部有实机检查设置它；非测试代码 `unwrap` 0、`allow` 0；`unsafe` 5 处全部带 SAFETY；API 版本号和 fallback 标志各只定义一处；没有在代码里写死的模型名；密钥不进日志 |
| 3 | 可复现性 | release | 3 次结果相同 | — | 同样的输入跑两次，3 个请求（纠正、建议、解释）逐字节相同；解释框截图 0 像素差异；第 1、2 轮的实机数字 83 行 0 处不同 |

### 已知限制

- **没有用真实后端验证过。** 全部检查都用本机的假服务。真实的 Claude 后端需要用户提供密钥后，手工验证一次。
- 纠正只在输出看起来是"命令不存在"时出现。其他原因的失败（参数错了）不会弹出纠正。
- PowerShell 自带的灰色预测出现时，uni-term 的建议不显示（只在光标右边为空白时显示）。
- 每次请求都新开一个线程；连续快速停顿时可能同时有几个请求在途，过期的答案会被丢掉。
- `ut` 以外的程序不会去取 `--help`：运行它们可能有副作用。

## 2026-11-18 · M3 shell 钩子、命令历史、候选列表

范围：
- `crates/history`（新库 `uni-history`）：SQLite 历史库、密钥过滤、数据目录 `UNI_TERM_DATA_DIR`。
- `crates/uni-term`：`marks.rs`（标记扫描器）、`prompt.rs`（提示符状态）、`recorder.rs`（写库线程）、`candidates.rs`（候选列表）、`hooks/`（pwsh、bash、zsh、fish 的钩子和 cmd 的 `PROMPT`）、`[history]` 配置。
- `crates/ut`：`ut history`；`ut` 自己进入命令目录。
- `tools/verify.ps1` 的 `history` 一节、`tools/linux-test.sh` 的钩子检查、`crates/history/tests/speed.rs`。

检查手段：
- 测试 148 项，其中密钥测试集 100 行（50 行含密钥、50 行不含）。
- 性能测试：10 万条命令、1000 次查询，用固定的生成器。
- 实机检查 73 项，其中 history 一节 15 项。
- WSL 里 bash、zsh、fish 各自在 pty 中运行，检查 8 个标记。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 性能 | 10 万条历史下 p95 83 ms（要求 5 ms），每次写入 3.8 ms。 | 结构：每次提交都刷盘；按时间排序要逐行回表；对每个候选单独查询 | `synchronous=NORMAL`；`(text, last_at)` 覆盖索引；FTS 按 rowid 倒序取；用一条 `json_each` 查询"在当前目录跑过"；`last_exit` 存进表。p95 降到 7.7 ms。 |
| 2 | 性能（实测定位） | 1 个字符的前缀（"c" 匹配 2.5 万行）要 4 ms；短前缀全排序是瓶颈。我先后猜了两个原因（IN 子查询全表扫描、WAL 未检查点），都被测量否定。 | 结构 | 生成列 `head1`、`head2` 加 `(head, last_at)` 索引；内存映射；每路召回 100 行。p95 降到 3.8 到 4.8 ms。 |
| 3 | 性能余量 | 有一轮 p95 测到 5.10 ms：余量太小，会时过时不过。 | 结构：3 个字符以上总要再跑一次 FTS | 前缀召回已满 100 行时不做 FTS。p95 降到 2.9 到 3.7 ms，中位数 1.1 到 1.3 ms。 |
| 4 | 正确性 | 密钥漏了两种：`npm_` 开头的 token，`--pass=x` 这个选项。 | 边界遗漏 | 补上这两种形状。 |
| 5 | 误伤 | `auth` 会匹配 `--author=`，正常的 `git commit --author=...` 不入库。 | 边界遗漏 | 改为 `auth\b` 加单列 `authorization`；测试证明 `MY_AUTH=x` 仍会被拒绝。 |
| 6 | 机制通路存活 | PowerShell 启动时执行的 `-Command ". 'bin.ps1'; . 'hook.ps1'"` 被记成一条命令。 | 边界遗漏：这条命令进入历史，晚于钩子记下历史编号 | 第一个提示符只记下编号，不报告命令。 |
| 7 | 界面 | 候选列表偏下约 2 行：用窗口坐标，去定位终端区域里的元素。 | 边界遗漏 | 改用终端区域的坐标。 |
| 8 | 机制通路存活 | cmd.exe 的钩子从未生效：只在 `PROMPT` 未设置时才设置它，而 Windows 的环境里默认就有 `PROMPT=$P$G`。 | 边界遗漏：前提不成立 | 包住用户已有的提示符，在前后加标记。 |
| 9 | 一致性 | `history.limit` 没有实机检查。 | 检查缺口 | 补上：`limit = 1` 时第 2、3 行区域差 7018 像素，第 1 行 0 像素。 |
| 10 | 一致性 | `ago()`、`now_ms()` 在两个程序里各有一份。 | 结构：重复实现 | 合并到 `uni-history`。 |
| 11 | **用户数据** | **测试写进了用户的 PowerShell 历史文件**，有两处来源：(a) M1 起就有的单元测试 `typed_text_reaches_the_program` 启动用户的 pwsh 并敲入 `Write-Output (6*7)`，每跑一次 `cargo test` 写一行；(b) 实机检查的规则是"指定了 `program` 就不是 PowerShell"，而 `powershell.exe` 那项检查恰好指定了它。 | 共性，结构缺陷：两个假设都不成立；验收脚本又只在实机检查前后比较字节数，覆盖不到 `cargo test` | (a) 测试改用 cmd.exe 和 sh；(b) 按程序名判断是否是 PowerShell；(c) 验收脚本改为在整轮前后比较字节数。用户历史里已有 4 行测试命令（2 行 `Write-Output (6*7)`、2 行 `echo powershell-one`），没有擅自删除。 |

检查工具自身的问题（同样记账）：
- 排序测试的期望顺序是我手算错的；改为写死按公式算出的分数：8.18、5.27、4.18、3.27、2.68、0.72。
- `History` 是 PowerShell 自带的别名，覆盖了检查脚本里同名的函数。
- 检查脚本里的变量 `$failed` 正是统计失败数用的变量，被我赋成了字符串；如果没有报错，失败数会被悄悄清掉。
- WSL 的钩子检查把含空格和括号的 `PATH` 拼进命令串，导致 3 种 shell 全部"缺标记"；改用固定的 `PATH`。
- 第 3 轮第一次做时，有两项检查本身没有验证到东西：一项比较时去掉了命令文本，一项用 1 个字符查到空结果。已修正，第 3 轮整轮重做。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | 实机 | 其他数字 |
|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 148/148 | 73/73 | p95 2.91 ms（p50 1.08）；99/99 个命令启动；Linux 36/36；bash、zsh、fish 各 8/8 标记；GNU grep 104/104；用户历史文件 87243 → 87243 字节 |
| 2 | 静态一致性 | release | 148/148 | 73/73 | 非测试代码 `unwrap` 0、`allow` 0；两个程序里 `pub` 0；`unsafe` 5 处全部带 SAFETY；19 个配置项全部被读取、全部有实机检查；4 个环境变量都在帮助里；6 个钩子文件都会写出；p95 3.22 ms |
| 3 | 可复现性 | release | 3 次结果相同 | — | 同样的命令在两个新数据目录里历史相同（3 条，次数、退出码、文本都相同）；钩子文件两次写出哈希相同；同一历史文件查询 3 次结果相同；性能测试两轮都是 7712 个候选；第 1、2 轮实机 23 行数字 0 处不同 |

### 已知限制

- keepane 里的候选列表没做：要改 keepane（wmux 仓库），需要用户确认。
- **PowerShell 的 Tab 补全仍给出 `\` 路径。** M2 记录里说要在 M3 处理，但 M3 计划里没有列这一项，这次也没有做。要做的话，需要改写 PSReadLine 的 Tab 键处理，有误改字符串内容的风险，留待以后。
- 候选列表显示时，↑、↓ 归列表，不再交给 shell 翻历史（这是需求本身的规定）。
- 不知道是哪种 shell 时（钩子没有说），能显示列表，但不能填入。
- 回滚区已满时，如果输入过程中屏幕滚动，读到的输入位置可能有偏差。
- bash 的 `PROMPT_COMMAND` 是数组时（bash 5.1 起支持），钩子只会接上数组的第一个元素。
- 两个 uni-term 同时启动时会同时写钩子文件，没有加锁。
- PowerShell 的退出码：cmdlet 失败时记为 1；`$LASTEXITCODE` 可能是更早那条原生命令留下的值。
- GUI 只在 Windows 上实测；bash、zsh、fish 只在 WSL 里验证了标记输出，没有验证 GUI。

## 2026-11-17 · M2 命令集

范围：`crates/ut`（multi-call 程序：uutils coreutils 0.12 的 90 个命令，Unix 上另加 15 个；findutils、sed、diffutils；基于 ripgrep 搜索库的 GNU 兼容 `grep`；基于 jaq 的 `jq`；`which`；`--links`；Windows 上的 `/` 路径和通配符展开），`crates/uni-term/src/shell.rs` 与 `start.ps1`（命令目录放在 PATH 最前；PowerShell 启动脚本；`[commands]` 配置），`tools/round.ps1`、`tools/linux-test.sh`、`tools/verify.ps1` 的 commands 部分。命令数：Windows 99 个，Linux 114 个。

代码规范：按 BeautifulRust 执行（`cargo fmt`、`clippy -D warnings`、workspace lints）。初次接入时有 290 条 clippy 发现，已全部处理为 0。

检查手段：
- 单元测试和集成测试 111 项。其中 84 条命令记录，Windows 和 Linux 对比的是同一份文件，逐字节比较。
- `ut` 的 grep 与 GNU grep 3.12 对比 104 项，stdout、stderr 和退出码都比。
- 99 个命令各启动一次。
- `tools/verify.ps1` 实机检查 59 项，含 M1 的 30 项。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 机制通路存活 | `diff --help` 报"unrecognized option"，退出码 2（uutils diffutils 没有）。 | 边界遗漏 | `diff` 自己回答 `--help` 和 `--version`；`--` 之后的 `--help` 当作文件名。 |
| 2 | 与 GNU 对比 | grep 有 4 处与 GNU 不同：`^*` 里的星号；`-m N` 之后不再输出 `-A` 上下文；`--exclude` 不作用于命令行直接给出的文件；`-m 0`。 | 边界遗漏 | 逐项修正。对比项从 49 增加到 104，0 处不同。 |
| 3 | 静态一致性 | 16 个配置项里有 5 个没有实机检查（font.family、terminal.padding、theme.cursor/selection/ansi）。 | 检查缺口 | 补 6 项检查，用主题里不存在的颜色确认像素只能来自配置。光标 152 像素，正好 8×19 一格。 |
| 4 | 用户新要求 | 终端里出现 Windows 的 `\` 路径。 | 新功能 | `pwd find realpath dirname du df mktemp readlink which` 输出 `/`；PowerShell 默认提示符显示 `/`；`UT_NATIVE_PATHS` 恢复 `\`。 |
| 5 | 机制通路存活 | 交互式 PowerShell 里 `pwd`、`find` 仍输出 `\`，而 `cmd /c pwd` 正确。原因：用户 profile 里的 "Coreutils for Windows" 片段重写每一行输入，把 cat、ls 等改去执行它自己的程序。**`Get-Command cat` 显示的是 uni-term 的程序，实际执行的却是另一个。** | 结构缺陷：之前"PATH 最前即生效"的假设不成立 | 启动脚本在 uni-term 的标签页里，把 uni-term 在用的命令名从该片段的列表中移除，不改用户的 profile。实机检查现在用"敲入命令后的实际输出"判定，不再只看 `Get-Command`。 |
| 6 | 跟进 #5 | 去掉该片段后，PowerShell 不展开 `*.txt`，Unix 用户的写法失效（那个片段原本靠调用方式让对方程序展开）。 | 结构缺陷 | `ut` 在 Windows 上按 Unix shell 的规则展开通配符。带引号的参数由启动脚本加 U+E000 标记，命令收到后去掉标记，原样使用。 |
| 7 | 代码正确性 | `ut` 启动的子命令（`find -exec`、`xargs`、`env`）也会展开参数，`grep 'a*'` 会被换成文件名。 | 共性，结构缺陷：错误假设"参数总来自交互式 shell" | 只保留一个机制：每个 `ut` 命令为它启动的程序设置 `UT_NO_GLOB`。`slash::rerun` 里逐个加标记的做法随之删除。测试已证明：去掉修复后测试失败。 |
| 8 | 边界 | `./*.txt` 丢了 `./`；`.*` 匹配到 `.` 和 `..`。 | 边界遗漏 | 与 bash 5.2 一致。4 个手工对比全部相同。 |
| 9 | 静态一致性 | `UNI_TERM_COMMANDS` 导出了，但没人读；启动脚本又用占位符写了一遍同一个目录。 | 同一个值有两个来源 | 启动脚本改读这个环境变量。变量缺失时标记逻辑不做任何事，在两个 PowerShell 版本里都验证过。 |
| 10 | 一致性 | `ut --links` 的提示、grep 遍历出错的提示仍是 `\`。 | 共性（`ut` 自己生成的路径，共 3 处） | 统一用 `slash::shown` / `found_name`。在 Windows 上用拒绝读取的临时目录实测：`grep: tree/sub/locked: Permission denied`。 |
| 11 | 机制通路存活 | 带 `-e`/`-l`/`-c` 的 grep 着色、`which` 输出 `cat.EXE`、`[` 收到的 argv0 带 `.exe`、PATH 未设置时出现空项（等于当前目录）。 | 边界遗漏 | 验收前已修，此处补记。 |

检查工具自身的问题（同样记账）：
- **实机检查把敲入的命令写进了用户自己的 PowerShell 历史文件。** 现在每个测试 shell 先敲一行 `Set-PSReadLineOption -HistorySaveStyle SaveNothing`，这一行本身带 "password"，所以 PSReadLine 也不保存它。每轮检查前后比较历史文件的字节数：87034 → 87034。
- 剪贴板是全机共享的。另一个程序在检查期间写剪贴板，导致 1 次误报。现在最多重试 3 次，结果里写明第几次。
- `round.ps1` 的 `$flag = if (...) { @('--release') }` 只有一个元素时变成字符串，`@flag` 按字符拆开传参，于是 release 构建失败。**我起初把这次失败判断为"8 个并行任务下 rustc 崩溃"，写进了脚本注释并告诉了用户；这个判断是错的。** 已更正。rustc 真实崩溃只在 32 个并行任务时出现过两次。
- 启动 uni-term 的 `-Type` 里少写 `{}`，而且命令解析到了系统装的 Microsoft coreutils `echo`（它也自己展开通配符），导致测试没有测到要测的东西。现在一律用 `ut` 的完整路径。

### 连续三轮干净

| 轮 | 视角 | 构建 | 测试 | clippy | 实机 | 其他数字 |
|---|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界输入 | debug | 111/111 | 0 | 59/59 | 99/99 个命令启动；Linux 33/33，84 条记录 0 处不同；GNU grep 104/104；历史文件 87034 → 87034 字节 |
| 2 | 静态一致性 | release | 111/111 | 0 | 59/59 | 非测试代码 `unwrap` 0、`allow` 0、`pub` 0；`unsafe` 5 处全部带 SAFETY；16 个配置项全部被读取、全部有实机检查；105 个 uutils 依赖与命令表一一对应；启动脚本 3 个占位符全部替换 |
| 3 | 可复现性 | 两者 | 3 次 4/4 | — | — | 命令记录连跑 3 次与 golden 逐字节相同；debug 与 release 的 `--list`、`--help` 相同；99 个命令的帮助连跑 2 次哈希相同（00B0A01F3A28FF76）；`--links` 第二次 made 0 / kept 99；通配符连跑 3 次结果相同（17 个名字）；启动脚本重写后哈希不变；GNU grep 对比连跑 2 次输出相同；第 1、2 轮实机数字 0 处不同 |

### 已知限制

- 来自 uutils 内部的路径仍是 `\`：`ls -R` 的目录标题，`find -exec` 里的 `{}`。用户自己输入的 `\` 原样显示。
- PowerShell 的 Tab 补全仍给出 `\` 路径（计划放到 M3 的 shell 集成）。
- 通配符：`**` 按 glob 库递归匹配，bash 默认不递归（zsh 递归）；盘符相对写法 `C:*.txt` 会匹配到以点开头的名字。
- 带引号参数的标记：以 U+E000 开头的参数会被去掉这个字符。这个字符属于私用区，正常输入不会出现。
- uutils 的报错信息跟随系统语言（本机是中文）；`find` 在 Windows 上按系统格式输出，由 `ut` 转成 `/`；没有 `awk`、`rg`；`cmp` 说 "char" 而不是 "byte"；`cut -c` 按字节计。
- 只在 Windows 11（pwsh 7.6、Windows PowerShell 5.1、cmd）和 WSL Ubuntu 上测过。macOS 未运行。
- 实机检查在用户的真实 profile 下运行：pwsh 7 带 profile 和不带 profile 都测过，5.1 只测了不带 profile 的情况。

## 2026-11-17 · M1 终端基础

范围：`crates/uni-term`（按格定位的网格渲染、颜色与属性、选择、复制粘贴、回滚、鼠标上报、输入法文本通路、字体回退、连字开关、标签页、配置文件、`--replay`）、`tools/shot.ps1`、`tools/verify.ps1`、`tools/fetch-conpty.ps1`。

检查手段：单元测试 59 项；`tools/verify.ps1` 实测 30 项（启动真实窗口，向它自己的窗口句柄投递输入，回放它录下的输出流并比较截图像素）。

### 发现并修掉的问题（每次发现后干净轮数归零）

| # | 视角 | 问题 | 定性 | 处理 |
|---|---|---|---|---|
| 1 | 机制通路存活 | 连字从未生效。开和关的截图 0 像素差异。**我在 M0 记录里写"连字已渲染"是看错了截图。** | 结构缺陷：GPUI 的 Windows 排版把空的特性列表当成"关闭全部特性" | 始终显式写出 `calt` 的值。修后开关相差 563 像素，中文部分 0。全仓只有 1 处构造字体特性。 |
| 2 | 真实程序 | nvim 里含 emoji 或组合字符的行之后整屏错位。 | 结构缺陷：系统自带 ConPTY 会重绘输出，行间靠自动换行衔接，它的字符宽度算法和终端不一致 | 随程序附带新版 ConPTY 1.25.261109001（微软 MIT，NuGet 包，SHA-256 固定）。`portable-pty` 优先加载它。修后回放与 nvim 实际布局一致。 |
| 3 | 边界 | `-e 不存在的程序` 退出码是 0。配置里的 shell 不存在时窗口一闪而过。 | 边界遗漏 | 显式命令失败：退出码 1。配置的 shell 失败：改用默认 shell 并在标签页里说明。 |
| 4 | 静态一致性 | 响铃通知被产生但没人处理。 | 死代码 | 删除该通知。 |
| 5 | 代码正确性 | pty 输出队列无上限。 | 资源 | 改为有界队列（256 次读取），读线程会等待。 |
| 6 | 代码正确性 | 窗口没有可用空间时把屏幕缩成 2×1。 | 边界遗漏 | 放不下最小屏幕时保持原尺寸。 |
| 7 | 代码正确性 | 配置报错原文写上屏幕，可带控制字符。 | 边界遗漏 | 写入前去掉换行以外的控制字符。 |
| 8 | 代码正确性 | 输入法发来空文本也清选区并滚动。光标越界时排版层会 panic。 | 边界遗漏 | 空文本不处理；越界光标不画。 |
| 9 | 发布构建 | release 是窗口程序：在终端里 `--help` 不输出；stdout 管道关闭时 `print!` 触发 panic。 | 结构缺陷（Windows 子系统） | 启动时接入父控制台；stdout 写失败时丢弃而不 panic。 |
| 10 | 交互 | 鼠标上报模式下一格滚轮发了 3 次上报，nvim 滚 9 行。 | 边界遗漏 | 3 行滚轮合成 1 次上报。修后一格滚 3 行。 |
| 11 | 环境 | 从 keepane 窗格里启动时，shell 继承了 `KEEPANE_*`，keepane 拒绝嵌套。 | 结构缺陷 | 启动 shell 时去掉 `KEEPANE*`、`TMUX`、`TMUX_PANE`、`STY`。 |

检查工具自身的问题（不是产品问题，但同样记账）：全局 SendKeys 在窗口不在前台时会把按键发到别的程序，已改为向窗口句柄投递消息；多标签页共用一个日志导致回放互相覆盖，已改为每个会话一个文件；截图逐像素比较会因 GPU 混色舍入偶发差 1/255（11 次运行里 4 次，每次 2 个像素，输出流哈希完全相同），已加 2/255 容差。

### 连续三轮干净

| 轮 | 视角 | 构建 | 单元测试 | clippy | 实测 | 其他数字 |
|---|---|---|---|---|---|---|
| 1 | 机制通路存活 + 边界与退化输入 | release | 59/59 | 0 | 30/30 | 连字 563 px；回退字体 342 px；行高 4541 px；回滚上限 1325 px；2 万行输出全部到达；遗留进程 0 |
| 2 | 静态一致性 + 代码正确性 | debug | 59/59 | 0 | 30/30 | 14 个配置项全部被读取；8 个命令行参数全部被处理；非测试代码 `unwrap` 4（都是锁）、`expect` 1（开窗）、`panic!` 0、`unsafe` 1（带 SAFETY 说明）；遗留标记 0 |
| 3 | 可复现性 | release | 3 次都是 59/59 | 0 | 30/30 | 同一份录制流回放 6 次（debug 3 + release 3）哈希全部相同；设置类检查连跑两遍输出逐行相同 |

### 已知限制

- 输入法的"组合中"状态（拼音候选窗、预编辑文字）没有自动化验证。已验证的是提交文本的通路（`WM_CHAR`，中文字符能进 shell）。
- 带 Ctrl、Shift、Alt 的组合键在检查里通过共享键盘状态发送，没有按真实键盘。
- 只在 Windows 11 上实测。macOS 和 Linux 的代码路径已写，未运行。
- release 构建在 32 并行任务下 rustc 两次崩溃（`STATUS_ACCESS_VIOLATION`，崩在不同 crate 上），`-j 6` 下 3 次都成功。
- Shift-Enter 发送换行符（Claude Code 里是换行）。PowerShell 里它不是"续行"，要等实现 win32-input-mode 或 kitty 键盘协议。
- release 构建在终端里打印时不阻塞 shell，文字会出现在下一个提示符之后。

## 2026-11-16 · M0 技术验证（spike）+ 网页 demo

范围：`crates/uni-term`（GPUI 窗口 + pty + 屏幕文字 + 按键）、`demo/index.html`。

| 轮 | 视角 | 做了什么 | 结果 | 发现 |
|---|---|---|---|---|
| 1 | 代码正确性 | `cargo test`、`cargo clippy --all-targets` | 8/9 通过；clippy 1 条警告 | 测试 `the_end_of_the_program_is_reported` 不喂输出，ConPTY 的光标询问无人回答，子程序卡住。clippy：`bool::then` 的多余闭包。两处已修，本轮不计数。 |
| 2 | 机制通路存活 | 重跑测试和 clippy；启动窗口，用 SendKeys 输入 `echo`，截图 | 9/9 通过；clippy 0 条；窗口标题 `uni-term`，截图显示 PowerShell 7.6.10 提示符和回显，`-> => !=` 连字已渲染 | 干净。已知限制：SendKeys 发出的中文没有进入终端（需要 M1 接 `EntityInputHandler`）。 |
| 3 | 可复现性 | `cargo test` 连跑 3 次 | 3 次都是 9/9，耗时 0.39 s、0.41 s、0.41 s | 干净。 |

连续干净轮数：2（第 2、3 轮）。第三个干净轮没有做：用户要求先看方案和 demo，正式实现暂停。M1 开工时从 0 重新计数。

demo 页面（agent-browser 0.43.0，视口 1400×900）：

| 场景 | 结果 |
|---|---|
| 输入 `git` 后的候选列表，↓ 两次 | 6 条候选，选中 `git commit -m "wip"` |
| `cat data.json \| jq …`，`view photo.png` | 输出 3 行；1 个 canvas |
| 关闭"图形界面"后 `view`，`--mode braille` | 2 个字符画，状态栏显示"半块字符回退" |
| macOS + agent 侧栏 + `md README.md` | 1 个 markdown 块，4 个 agent 卡片 |
| `gti status`，Ctrl-E 解释 `tar …` | 纠正卡片 1 个，解释表 5 行 |
| 输入 `car`，按 → | 灰色建议 `go test -p uni-term`，接受后为 `cargo test -p uni-term` |
| Windows + 系统命令模式 | `jq` 报未找到；`which cat` 显示是 PowerShell 别名 |
| `view demo.mp4` | 600 ms 内同一像素由 `230,183,119` 变为 `149,108,121` |
| JS 报错 | 0 条 |

### 追加：解释和纠正改为弹窗（同日）

用户要求：解释窗口改为弹窗，回车后消失；纠正卡片同样改为弹窗。两者共用 `showPop`。

| 操作 | 弹窗数 | 滚动记录里的卡片 | 输入行 |
|---|---|---|---|
| 运行 `gti status` | 1（纠正） | 0 | 空 |
| Enter | 0 | 0 | `git status`，未运行 |
| 再按 Enter | 0 | 0 | 空，输出 `On branch main` |
| Esc | 0 | 0 | 空 |
| 输入 `l` | 0 | 0 | `l` |
| Ctrl-E | 0 | 0 | 空 |
| 点弹窗里的按钮 | 0 | 0 | `git status` |
| Ctrl-E 解释 `tar …`，再 Enter | 1 → 0 | 0 | 不变，未运行 |
| 运行 `nosuchcmd`（没有已知修正） | 0 | 0 | 空 |

终端写满时：纠正弹窗在 861–978 px，输入行在 982 px，可见区域 456–1016 px。JS 报错 0 条。

第一轮截图发现并修掉 4 处：低分辨率下星星变成白块；星星排成虚线；`tar` 的参数解释不准；`✗` 让提示符右移 3 px。
