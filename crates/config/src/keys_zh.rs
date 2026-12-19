//! Each setting's Chinese name and help, and each table's Chinese name, by its name in the file.
//! A test holds them to [`crate::KEYS`]: every setting has one, and each names a setting.

/// The Chinese name and help of the setting called `name`.
pub(crate) fn of(name: &str) -> Option<(&'static str, &'static str)> {
    ZH.iter().find(|(named, _, _)| *named == name).map(|(_, title, help)| (*title, *help))
}

/// The Chinese name of the table `section`.
pub(crate) fn section(section: &str) -> Option<&'static str> {
    SECTIONS.iter().find(|(named, _)| *named == section).map(|(_, title)| *title)
}

const SECTIONS: [(&str, &str); 18] = [
    ("language", "语言"),
    ("font", "字体"),
    ("shell", "Shell"),
    ("terminal", "终端"),
    ("window", "窗口"),
    ("keys", "快捷键"),
    ("theme", "主题"),
    ("markdown", "Markdown"),
    ("prompt", "提示符"),
    ("effects", "动效"),
    ("commands", "命令"),
    ("history", "历史"),
    ("ai", "AI"),
    ("agents", "Agent"),
    ("updates", "更新"),
    ("images", "图片"),
    ("mail", "邮件"),
    ("secrets", "密钥"),
];

/// Name in the file, Chinese name, Chinese help.
const ZH: [(&str, &str, &str); 111] = [
    ("language.shown", "显示语言", "设置名称和说明用的语言，也告诉插件：en 英文，zh 中文。不设置：跟随系统。"),
    ("font.family", "字体", "字体。"),
    ("font.size", "字号", "字的大小，单位是像素。"),
    ("font.line_height", "行高", "一行的高度，是字号的几倍。"),
    ("font.ligatures", "连字", "字体有连字时，-> 和 != 这类写法画成一个字形。"),
    ("font.fallbacks", "备用字体", "字体里没有的字，依次到这些字体里找。"),
    (
        "shell.program",
        "Shell 程序",
        "新标签页运行的程序。不设置：Windows 上是 PowerShell，其他系统是你的 login shell。",
    ),
    (
        "shell.args",
        "Shell 参数",
        "它的参数。写了自己的参数时，UnifyTerm 不再给 shell 加东西：没有历史记录钩子，不以 login 方式启动。",
    ),
    ("terminal.scrollback", "回滚行数", "每个标签页保留的行数。"),
    ("terminal.padding", "内边距", "窗口边缘和文字之间的像素。"),
    (
        "window.system_title_bar",
        "系统标题栏",
        "标签栏上方显示系统的标题栏。不显示时，标签栏就是标题栏。Linux 上总是显示。",
    ),
    ("window.tab_bar", "标签栏", "always 一直显示；auto-hide 平时收起，指针移到窗口顶边时出现。"),
    ("keys.new_tab", "新建标签页", "新建标签页的键。写成 ctrl-shift-t；几个键用逗号隔开；空：不设键。"),
    ("keys.close_tab", "关闭标签页", "关闭当前标签页的键。"),
    ("keys.next_tab", "下一个标签页", "切到下一个标签页的键。"),
    ("keys.previous_tab", "上一个标签页", "切到上一个标签页的键。"),
    ("keys.copy", "复制", "复制选中内容的键。"),
    ("keys.paste", "粘贴", "粘贴的键。"),
    ("keys.select_all", "全选", "选中标签页里全部内容（包括历史）的键。"),
    ("keys.agents", "Agent 侧栏", "显示或隐藏 agent 侧栏的键。"),
    ("keys.tab_bar", "收起标签栏", "收起标签栏、或让它回来的键。"),
    ("keys.full_screen", "全屏", "进入或退出全屏的键。"),
    ("keys.explain", "解释命令", "解释当前这行命令的键。"),
    ("keys.mail", "邮件", "在窗口里显示邮件、或回到终端的键。"),
    ("keys.mail_add", "添加邮箱", "显示邮件并打开添加邮箱表单的键。"),
    ("keys.side", "插件侧栏", "显示终端右边的插件栏并进入它、或隐藏它的键。"),
    ("keys.plugins", "插件页", "显示插件页的键：已安装的插件和它们的视图、可安装的插件、插件源。"),
    ("theme.name", "主题", "主题：UnifyTerm 自带的，或主题文件夹里的文件（ut theme）。不设置：paper-dark。"),
    ("theme.foreground", "文字颜色", "文字的颜色。"),
    ("theme.background", "背景颜色", "文字后面的颜色。"),
    ("theme.cursor", "光标颜色", "光标的颜色。"),
    ("theme.selection", "选中颜色", "选中文字后面的颜色。"),
    ("theme.bar", "栏颜色", "标签栏和侧栏后面的颜色。"),
    ("theme.panel", "面板颜色", "文字上方的列表、框后面的颜色，也是卡片后面的颜色。"),
    ("theme.well", "高亮颜色", "当前标签页后面、指针所指之处后面的颜色。"),
    ("theme.rule", "分隔线颜色", "两部分之间那条线的颜色。"),
    ("theme.edge", "边框颜色", "列表或框四周那条线的颜色。"),
    ("theme.muted", "次要文字颜色", "不那么重要的文字的颜色。"),
    ("theme.symbol", "符号颜色", "小符号的颜色，比如当前标签页里的那个。"),
    ("theme.ansi", "16 色", "16 种颜色：黑、红、绿、黄、蓝、品红、青、白，然后是亮色的这 8 种。"),
    ("theme.opacity", "不透明度", "窗口挡住后面东西的程度：1 全部挡住。文字、列表和框永远不透明。"),
    ("theme.blur", "毛玻璃", "透过窗口看到的东西变模糊，像隔着毛玻璃。"),
    ("theme.picture", "侧栏图片", "显示在侧栏底部的图片文件：在这个文件旁边，或 UnifyTerm 自带的一张（aurora.png）。"),
    ("theme.rounding", "圆角", "标签、卡片、列表和框的圆角大小，单位是像素：0 是直角。"),
    ("theme.corners", "窗口圆角", "窗口自己的四角：round 圆角，small 小圆角，square 直角。只在 Windows 11 上有效。"),
    ("theme.wallpaper", "壁纸", "画在文字后面、铺满整个窗口的图片文件。"),
    ("theme.wallpaper_opacity", "壁纸不透明度", "壁纸盖在文字背景色上显示多少：0 不显示，1 全部显示。不设置：0.25。"),
    (
        "markdown.theme",
        "Markdown 主题",
        "Markdown 的样子：窗口里的消息、插件的行详情，和 ut md。follow：跟随终端主题的颜色，和以前一样；其余是各自的纸面，来自 smep。",
    ),
    (
        "prompt.enabled",
        "提示符",
        "新标签页里由 UnifyTerm 写提示符（光标左边那段），commands.everywhere 打开时每个 shell 都是。关闭：用你自己的。",
    ),
    (
        "prompt.style",
        "提示符样式",
        "lean 彩色文字；classic 一条色带、细线；rainbow 每段一种颜色；plain 只用 ASCII。不设置：用主题的，否则 lean。",
    ),
    ("prompt.separator", "分隔形状", "classic 和 rainbow 里段与段之间的形状。由 UnifyTerm 画，不需要特殊字体。"),
    ("prompt.lines", "提示符行数", "1：输入在各段后面。2：各段在上，输入在下。不设置：2。"),
    ("prompt.left", "左侧内容", "左边的各段，按顺序：dir、git、status、duration、venv、time。"),
    ("prompt.right", "右侧内容", "右边的各段：2 行时在第一行末尾；1 行时在 zsh 和 fish 的行末。"),
    (
        "prompt.gradient",
        "渐变",
        "off 每段用自己的颜色；segments 每段渐变到下一段的颜色；whole 整侧用 prompt.colors 渐变。",
    ),
    ("prompt.colors", "渐变颜色", "whole 渐变的颜色，从左到右：主题色名（cyan、bright-blue）或 #rrggbb。"),
    ("prompt.dir_color", "目录颜色", "目录的颜色；写两个：它自己的渐变。不设置：blue。"),
    ("prompt.git_color", "Git 颜色", "没有改动时 Git 的颜色。不设置：green。"),
    ("prompt.git_dirty_color", "Git 有改动颜色", "有改动时 Git 的颜色。不设置：yellow。"),
    ("prompt.status_color", "退出码颜色", "失败命令的退出码的颜色。不设置：red。"),
    ("prompt.duration_color", "耗时颜色", "命令用时的颜色。不设置：yellow。"),
    ("prompt.venv_color", "Python 环境颜色", "Python 环境的颜色。不设置：cyan。"),
    ("prompt.time_color", "时间颜色", "时间的颜色。不设置：bright-black。"),
    (
        "prompt.shine",
        "流光",
        "一道光扫过最新提示符的文字：once 每个新提示符一次；loop 每隔 prompt.shine_every 秒一次。",
    ),
    ("prompt.shine_every", "流光间隔", "shine 为 loop 时两道光之间的秒数。不设置：4。"),
    ("effects.enabled", "动效总开关", "关闭：什么都不动，不管主题怎么写。不设置：开。"),
    (
        "effects.background",
        "动态背景",
        "文字后面动的东西：aurora 极光光带，space 飘过的星星，ember 上升的火星。不设置：用主题的，否则 none。",
    ),
    ("effects.cursor_glide", "光标追踪", "光标跳到新位置时，用几帧滑过去。不设置：开。"),
    ("effects.cursor_trail", "光标拖尾", "光标移动时，从原位置拖出一段会缩短的影子。"),
    (
        "effects.cursor_vfx",
        "跳转特效",
        "光标一次跳 3 格以上时，在落点画的效果：ripple 涟漪，sonicboom 音爆，pixiedust 仙尘，railgun 轨道炮，torpedo 鱼雷，wireframe 线框。",
    ),
    ("effects.cursor_glow", "光标辉光", "光标周围一圈光，用光标的颜色。"),
    ("effects.cursor_blink", "光标闪烁", "fade：光标淡入淡出，最后一次按键 15 秒后停止；off：一直显示。不设置：fade。"),
    (
        "effects.command_flash",
        "命令反馈",
        "命令结束时窗口边缘亮一下：成功绿，失败红；别的标签页里的长命令结束时，那个标签页会闪。",
    ),
    ("effects.typing_sparks", "打字粒子", "每按一个键，光标处迸出几颗火花。"),
    ("commands.builtin", "内置命令优先", "在每个 shell 的 PATH 里，UnifyTerm 的命令排在系统的前面。"),
    ("commands.system", "保留系统命令", "即使内置命令优先，这些命令仍用系统的：find、sort。"),
    (
        "commands.everywhere",
        "所有 shell 都用",
        "命令和提示符在每个 shell 里都有（别的终端、keepane、agent 的）：启动时运行 ut shell enable。",
    ),
    ("history.enabled", "命令历史", "记下 shell 运行过的命令。关闭：没有 shell 钩子，没有历史文件。"),
    ("history.candidates", "历史候选", "输入时显示以前的命令列表。"),
    ("history.limit", "候选条数", "列表最多显示几条命令。"),
    (
        "ai.provider",
        "模型来源",
        "帮你写命令的模型：一个服务（anthropic、openai、openai-compatible）、本机的模型服务（ollama、lm-studio、vllm）、一个 agent 的命令行（claude-code、codex、pi、command），或 none。",
    ),
    ("ai.model", "模型", "模型的名字，按服务的叫法：claude-opus-5-5。agent 的命令行不写时用它自己的。"),
    ("ai.base_url", "服务地址", "服务在哪里：openai-compatible 必须写；其他只在地址和默认的不同时写。"),
    ("ai.api_key_env", "密钥环境变量", "保存密钥的环境变量。密钥本身从不写进这个文件。"),
    (
        "ai.command",
        "回答命令",
        "provider 为 command 时：回答问题的程序和它的参数。它从输入读问题，或在 {prompt} 处拿到问题。",
    ),
    ("ai.suggest", "命令补全", "输入时用灰字显示命令的其余部分。agent 的命令行不提供：太慢。"),
    ("ai.fix", "命令纠正", "找不到命令时，给出改正后的命令。"),
    ("ai.explain", "命令解释", "解释命令每一部分的意思（Ctrl-Shift-E）。"),
    ("ai.ask", "用话写命令", "以 # 开头的一行是一句话：按 Enter 把它变成命令。"),
    ("ai.ask_enter", "命令执行方式", "由一句话变成的命令：manual 放到输入行上；auto 在命令只读不改时直接运行。"),
    ("agents.sidebar", "显示 Agent 侧栏", "窗口打开时显示 agent 侧栏。"),
    ("agents.poll_ms", "刷新间隔", "侧栏显示时多久问一次 agent，单位是毫秒。"),
    ("agents.command", "列出命令", "以 JSON 打印 agent 列表的程序和它的参数。"),
    ("agents.focus", "切换命令", "把 agent 的窗格调到前面的程序；{pane} 是它的编号。"),
    (
        "updates.check",
        "检查更新",
        "每天问一次 GitHub 有没有新版 UnifyTerm，有就在标签栏上写出；并读插件源，看从源装的插件有没有新版本。",
    ),
    (
        "images.mail",
        "邮件图片",
        "邮件里的图片：click 点了才下载（这样发件人的一像素图片就不知道你何时读了邮件）；show 立即下载。",
    ),
    ("images.plugins", "插件图片", "插件消息里的图片（文章的配图）：show 立即下载；click 点了才下载。"),
    ("mail.address", "邮箱地址", "你的邮箱地址：me@example.com。空：不用邮件。"),
    (
        "mail.imap",
        "IMAP 服务器",
        "IMAP 服务器，写成 主机:端口（993）。空：按地址的域名来：qq.com、163.com、126.com、gmail.com、icloud.com 等。",
    ),
    ("mail.smtp", "SMTP 服务器", "SMTP 服务器，写成 主机:端口（465，或用 STARTTLS 的 587）。空：和 mail.imap 一样。"),
    ("mail.login", "登录名", "登录用的名字。空：邮箱地址。"),
    (
        "mail.password_command",
        "密码命令",
        "打印密码（应用专用密码或授权码）的程序。空：用 ut mail login 存在 UnifyTerm 密钥里的那个。",
    ),
    ("mail.proxy", "代理", "socks5://主机:端口 或 http://主机:端口：通过它连服务器，比如国外的邮箱。空：直连。"),
    ("mail.days", "同步天数", "第一次同步读多少天的邮件。"),
    (
        "mail.on_new",
        "新邮件命令",
        "每封新邮件运行一次的程序：{thread} {from} {subject} {snippet}；邮件以 JSON 从输入给它。",
    ),
    ("mail.notify", "新邮件提示", "来邮件时在窗口里提示。"),
    (
        "mail.auth",
        "登录方式",
        "邮箱怎么登录：oauth2 在浏览器里登录（Microsoft）；auto 对 outlook.com、hotmail.com、live.com、msn.com 用 oauth2，其他用密码。",
    ),
    ("mail.oauth_client_id", "OAuth 应用 ID", "浏览器登录用的应用 ID，给自己注册了应用的组织用。空：用 UnifyTerm 的。"),
    (
        "mail.agents",
        "Agent 权限",
        "agent 通过 ut mcp 能对邮箱做什么：draft（读，写草稿由你发送），或 send（也能发送）。",
    ),
    ("mail.agents_most", "Agent 发送上限", "允许 agent 发送时，每个邮箱每小时最多发几封。"),
    ("secrets.key_command", "密钥命令", "打印用来加密密码和令牌的钥匙的程序（比如密码管理器）。空：由系统钥匙串保管。"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KEYS;

    #[test]
    fn every_setting_and_every_table_has_one_chinese_name_and_each_names_one() {
        for key in &KEYS {
            assert_eq!(ZH.iter().filter(|(named, _, _)| *named == key.name).count(), 1, "{}", key.name);
            assert!(section(key.section()).is_some(), "[{}] has no Chinese name", key.section());
        }
        for (named, title, help) in &ZH {
            assert!(crate::key(named).is_some(), "{named} is no setting");
            assert!(!title.is_empty() && !help.is_empty(), "{named}");
            assert_eq!(ZH.iter().filter(|(_, other, _)| other == title).count(), 1, "{title} names two settings");
        }
        for (named, _) in &SECTIONS {
            assert!(KEYS.iter().any(|key| key.section() == *named), "[{named}] has no setting");
        }
    }

    #[test]
    fn a_setting_is_called_by_its_name_in_english_and_by_its_chinese_name_in_chinese() {
        let size = crate::key("font.size").expect("a setting");
        assert_eq!(size.title(crate::Words::English), "font.size");
        assert_eq!(size.title(crate::Words::Chinese), "字号");
        assert_eq!(size.help(crate::Words::English), size.says);
        assert_eq!(size.help(crate::Words::Chinese), "字的大小，单位是像素。");
        assert_eq!(crate::section_title("font", crate::Words::English), "[font]");
        assert_eq!(crate::section_title("font", crate::Words::Chinese), "字体");
    }
}
