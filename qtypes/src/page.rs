//! 页：屏上的主框里的东西（QingOS ADR 0062）。app 交内容，系统画，系统管怎么走。
//! 页的内容是一棵控件树：数据，不是像素。系统照着画；agent 读的也是它。
//! 颜色和字号只能选主题里有的；要任意的样子，用画布。
//!
//! 一页有一个地址（[`Address`]）：app 的名字、页的名字、参数。系统记着前台的地址，向 app 要这一页。
//! 页写明自己的上一层（`parent`）。「回」由系统画，就是去上一层。

use crate::types::ToolSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Page {
    /// 谁的页。运行时盖上 app 的名字，app 改不了。
    #[serde(default)]
    pub from: String,
    /// 页的名字。版面上指向同一个 ref 的按钮会打开这一页；按钮的动作也带着它。
    #[serde(rename = "ref")]
    pub ref_: String,
    pub title: String,
    pub tree: Node,
    /// 旁白：一句完整的话。没有屏时系统念它。
    #[serde(default)]
    pub spoken: String,
    /// 上一层的地址。只写页的名字和参数时，指自己的页。最外面的页不写。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// 不要系统栏：内容占满屏。系统留着出口（菜单键，或点屏最上面的一条）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub bare: bool,
    /// 页的状态：正常、在等、出错。app 只报，系统画。
    #[serde(default, skip_serializing_if = "PageState::is_normal")]
    pub state: PageState,
    /// 不要系统栏的页交给系统的东西：按钮，或一条进度。平时不在屏上，系统放在出口引出的层里。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handed: Vec<Node>,
    /// 只在这一页能调的能力。agent 只在这一页在前台时看得到它们。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<ToolSpec>,
}

/// 页的状态。状态变了，页还是同一页。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum PageState {
    #[default]
    Normal,
    /// 在等：可以带一句话。
    Waiting {
        #[serde(default)]
        text: String,
    },
    /// 出错：带原因。第一行是短的一句（「没取到这本书」），系统画成大字；换行以后是说明。
    /// 系统给「再试」的按钮：再向 app 要一次这一页。
    Failed {
        #[serde(default)]
        text: String,
    },
}

impl PageState {
    pub fn is_normal(&self) -> bool {
        *self == PageState::Normal
    }
}

/// 人操作一个控件以后做什么。只有两种：去某一页，或调一个能力。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    /// 去某一页。只写页的名字和参数时，指自己的页。去一页不改变任何东西。
    Go { to: String },
    /// 调一个能力。和 agent 调它走同一条路。
    Call {
        name: String,
        #[serde(default)]
        args: Value,
    },
}

impl Do {
    pub fn go(to: impl Into<String>) -> Do {
        Do::Go { to: to.into() }
    }
    pub fn call(name: impl Into<String>, args: Value) -> Do {
        Do::Call { name: name.into(), args }
    }
}

/// 页的地址：app 的名字、页的名字、参数。写成 `weread/reader?book=12`。
/// 只写 app 名字的地址是 app 的入口：app 回答去哪一页。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub app: String,
    pub page: String,
    pub params: Vec<(String, String)>,
}

impl Address {
    /// 解一个完整的地址（`app/page?k=v`）。只有 app 名字时 `page` 是空的。
    pub fn parse(s: &str) -> Address {
        let (app, rest) = s.split_once('/').unwrap_or((s, ""));
        let mut a = Address::local(rest);
        a.app = app.to_string();
        a
    }

    /// 解 app 自己的一页（`page?k=v`），没有 app 的名字。
    pub fn local(s: &str) -> Address {
        let (page, q) = s.split_once('?').unwrap_or((s, ""));
        let params = q.split('&').filter(|kv| !kv.is_empty()).map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (unescape(k), unescape(v))
        });
        Address { app: String::new(), page: page.to_string(), params: params.collect() }
    }

    /// 写在页里的地址解成完整的：没有 `/` 的指 `app` 自己的页。
    pub fn resolve(app: &str, s: &str) -> Address {
        // 参数的值里的 `/` 已经编过码。问号前面有 `/` 才是带 app 名字的。
        let head = s.split('?').next().unwrap_or("");
        if head.contains('/') {
            Address::parse(s)
        } else {
            let mut a = Address::local(s);
            a.app = app.to_string();
            a
        }
    }

    pub fn new(page: &str) -> Address {
        Address { app: String::new(), page: page.to_string(), params: Vec::new() }
    }

    pub fn with(mut self, k: &str, v: impl ToString) -> Address {
        self.params.push((k.to_string(), v.to_string()));
        self
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// app 后面的那一段：`page?k=v`。页的 `ref` 存的是它。
    pub fn tail(&self) -> String {
        let mut s = self.page.clone();
        for (i, (k, v)) in self.params.iter().enumerate() {
            s.push(if i == 0 { '?' } else { '&' });
            s.push_str(&escape(k));
            s.push('=');
            s.push_str(&escape(v));
        }
        s
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.app.is_empty() {
            return f.write_str(&self.tail());
        }
        let tail = self.tail();
        if tail.is_empty() {
            f.write_str(&self.app)
        } else {
            write!(f, "{}/{}", self.app, tail)
        }
    }
}

/// 参数里的 `% & = ? / #` 和空白、控制字符换成 `%XX`。别的字（汉字也是）原样留着。
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '%' | '&' | '=' | '?' | '/' | '#') || c.is_whitespace() || c.is_control() {
            let mut b = [0u8; 4];
            for x in c.encode_utf8(&mut b).bytes() {
                out.push_str(&format!("%{x:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len()).then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(x) => {
                out.push(x);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Page {
    pub fn new(ref_: &str, title: &str, tree: Node) -> Self {
        Page {
            from: String::new(),
            ref_: ref_.into(),
            title: title.into(),
            tree,
            spoken: String::new(),
            parent: None,
            bare: false,
            state: PageState::Normal,
            handed: Vec::new(),
            caps: Vec::new(),
        }
    }

    /// 一页只有状态，没有内容：系统整页画「在等」。
    pub fn waiting(title: &str, text: impl Into<String>) -> Self {
        Page::new("", title, Node::col(vec![])).with_state(PageState::Waiting { text: text.into() })
    }

    /// 一页只有状态，没有内容：系统整页画「出错」和「再试」。
    pub fn failed(title: &str, text: impl Into<String>) -> Self {
        Page::new("", title, Node::col(vec![])).with_state(PageState::Failed { text: text.into() })
    }

    /// 上一层的地址。
    pub fn with_parent(mut self, addr: impl Into<String>) -> Self {
        self.parent = Some(addr.into());
        self
    }

    /// 不要系统栏。
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn with_state(mut self, s: PageState) -> Self {
        self.state = s;
        self
    }

    /// 不要系统栏的页交给系统的按钮和进度。
    pub fn hand(mut self, nodes: Vec<Node>) -> Self {
        self.handed = nodes;
        self
    }

    /// 这一页有没有内容：没有时系统整页画页的状态。
    pub fn is_empty(&self) -> bool {
        matches!(&self.tree, Node::Col { items, .. } | Node::Row { items, .. } if items.is_empty())
    }

    pub fn with_spoken(mut self, s: impl Into<String>) -> Self {
        self.spoken = s.into();
        self
    }

    pub fn with_from(mut self, from: &str) -> Self {
        self.from = from.into();
        self
    }

    /// 页上的字，一行一条。给 agent 读，给没屏的脸用。
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![self.title.clone()];
        self.tree.lines(&mut out);
        out
    }

    /// 页上旧写法的按钮：(名字, key)。
    pub fn buttons(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        self.tree.buttons(&mut out);
        out
    }

    /// 页上能操作的东西：(名字, 做什么)。交给系统的按钮也算。agent 和「念按钮上的字」用它。
    pub fn doings(&self) -> Vec<(String, Do)> {
        let mut out = Vec::new();
        self.tree.doings(&mut out);
        for n in &self.handed {
            n.doings(&mut out);
        }
        out
    }
}

/// 控件树的一个节点。只有这几种：控件长在系统里，app 只说要哪个。
/// 缺控件时补控件，不拿别的东西拼（ADR 0062 第 14 条）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "el", rename_all = "snake_case")]
pub enum Node {
    /// 竖着排。
    Col {
        items: Vec<Node>,
        #[serde(default)]
        gap: Gap,
    },
    /// 横着排。
    Row {
        items: Vec<Node>,
        #[serde(default)]
        gap: Gap,
    },
    Text {
        text: String,
        #[serde(default)]
        size: Size,
        #[serde(default)]
        tone: Tone,
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
    },
    /// 按钮：只做两件事之一，去某一页或调一个能力（`then`）。可以在字前面带一个图标。
    /// 旧的写法只有 `key`：点了 app 收到 `action`。新写的 app 不用。
    Button {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key: String,
        #[serde(default, skip_serializing_if = "is_false")]
        primary: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<Icon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        then: Option<Do>,
    },
    /// 一组切换钮：几个里选一个，`on` 是选着的那个的 key。比按钮小，没有箭头（「全部 / 爸爸 / 妈妈」）。
    /// 点了 app 收到 `action`，key 是那一个的 key；换哪个选着由 app 交新的页。
    Choice {
        items: Vec<ChoiceItem>,
        #[serde(default)]
        on: String,
    },
    /// 清单里的一条。开头是「08:30」这样的钟点会单独画一列。带 key 的能点：app 收到 key = item。
    Item {
        primary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secondary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        done: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        /// 开头画一个图标。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<Icon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        then: Option<Do>,
    },
    /// 一个图标。大小按字号的名字，颜色按主题的名字。
    Icon {
        icon: Icon,
        #[serde(default)]
        size: Size,
        #[serde(default)]
        tone: Tone,
    },
    /// 小标签：一小段字放在胶囊里，比如「已完成」「下雨 70%」。不能点。
    Tag {
        text: String,
        #[serde(default)]
        tone: Tone,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<Icon>,
    },
    /// 进度条：`value` 从 0 到 1。上面可以有一行字。
    Progress {
        value: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// 开关：一行字，右边一个开关。点了 app 收到 `action`，key 是这里写的；开还是关由 app 交新的页。
    Switch {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key: String,
        #[serde(default, skip_serializing_if = "is_false")]
        on: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        then: Option<Do>,
    },
    /// 一条横线。
    Divider,
    /// 一个框：上面可以有一行小标题，里面的东西之间画线。
    Group {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        items: Vec<Node>,
    },
    /// 占住剩下的地方：后面的东西推到底（竖着）或推到右边（横着）。
    Fill,
    /// 清单：会变长的一列东西。app 把全部的条目交来，不管一屏放几条。
    /// 放不下归这个控件：滚动还是翻屏，看机型。占住剩下的地方。
    List {
        items: Vec<Entry>,
        #[serde(default)]
        look: ListLook,
        /// 一条都没有时写的那句话。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// 数条目时用的量词：「本」「篇」。分屏时系统写「12 本 · 第 1 屏，共 2 屏」。不写就不写总数。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// 任务表（qingos 的 ADR 0067）：一件正在做的、分很多项的事。阶段、计数、一行一项，都能不写。
    /// 放不下归它：能拖着滚，没人碰时跟着正在做的那一行走。占住剩下的地方。
    Run {
        /// 几个阶段的名字：「找设备」「看端口」「细看」。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stages: Vec<String>,
        /// 现在在第几个阶段（从 0 数）。等于阶段的个数是都做完了。
        #[serde(default)]
        at: usize,
        /// 现在这个阶段做了多少，0 到 1。
        #[serde(default)]
        part: f32,
        /// 计数：最多四个。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        counts: Vec<Count>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<RunRow>,
    },
    /// 图：app 数据里的一个文件（`file`），或直接带着的字节（`data`，base64）。
    /// `alt` 是这张图的旁白：没有屏、图画不出来时用它。
    Image {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        mime: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        data: String,
        alt: String,
        #[serde(default)]
        size: Size,
    },
    /// 输入框（ADR 0062 第 27 条）：人打的字留在输入框里，app 不是每打一个字收一次事件。
    /// 这一页上的按钮调能力时，系统把输入框的值当参数带过去：参数的名字是 `name`。按钮自己写了这个参数的话，用按钮写的。
    /// 键盘是系统的层。密码在屏上不显示。agent 不用输入框，它直接调能力、填参数。
    Input {
        name: String,
        #[serde(default)]
        kind: InputKind,
        /// 旁边的说明：这一格填什么。
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        /// 现在的值。密码不要交回来。
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
        /// 空着时写在格子里的浅字。
        #[serde(default, skip_serializing_if = "String::is_empty")]
        hint: String,
    },
    /// 长文字：一段一段的字，比一屏长。app 交全部的段落和从哪里开始显示。
    /// 一屏放多少、滚动还是翻屏，归这个控件。人往下看，控件把新的位置告诉 app（事件 `position`）。
    /// 位置是「第几段的第几个字」，不是屏数。占住剩下的地方。
    LongText {
        /// 这段文字是什么：位置的事件带着它（哪一章）。
        name: String,
        paras: Vec<String>,
        #[serde(default)]
        para: u32,
        #[serde(default)]
        ch: u32,
        /// 开头的标题（章的名字）。从第 0 段的第 0 个字开始显示时才画。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// 已经在开头，人还往前翻。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Do>,
        /// 已经到末尾，人还往后翻。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Do>,
    },
}

/// 任务表的一个计数：一个数加一个词（「23」「台设备」）。带等级色的画成那个颜色。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Count {
    pub n: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
}

impl Count {
    pub fn new(n: impl ToString, label: impl Into<String>) -> Count {
        Count { n: n.to_string(), label: label.into(), tone: None }
    }
    pub fn tone(mut self, t: Tone) -> Count {
        self.tone = Some(t);
        self
    }
}

/// 任务表里一行的状态。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// 等着。
    #[default]
    Wait,
    /// 正在做。
    Doing,
    /// 做完了，没事。
    Done,
    /// 做完了，有问题。颜色用行上的等级色，没写是红。
    Problem,
}

/// 任务表的一行。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RunRow {
    pub title: String,
    /// 跟在名字后面的淡字：「80 443」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// 靠右的一句话：「看端口 54/90」「严重 1」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub state: RunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Do>,
}

impl RunRow {
    pub fn new(title: impl Into<String>) -> RunRow {
        RunRow { title: title.into(), ..Default::default() }
    }
    pub fn sub(mut self, s: impl Into<String>) -> RunRow {
        self.sub = Some(s.into());
        self
    }
    pub fn note(mut self, s: impl Into<String>) -> RunRow {
        self.note = Some(s.into());
        self
    }
    pub fn state(mut self, s: RunState) -> RunRow {
        self.state = s;
        self
    }
    pub fn tone(mut self, t: Tone) -> RunRow {
        self.tone = Some(t);
        self
    }
    pub fn then(mut self, d: Do) -> RunRow {
        self.then = Some(d);
        self
    }
}

/// 清单的一条。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub title: String,
    /// 第二行：小一号的字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// 靠右的短字：「读了 81%」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// 图：app 数据里的文件名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// 现在的那一条（正在读的那一章）。清单先显示它所在的那一屏。
    #[serde(default, skip_serializing_if = "is_false")]
    pub mark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Do>,
}

impl Entry {
    pub fn new(title: impl Into<String>) -> Entry {
        Entry { title: title.into(), ..Default::default() }
    }
    pub fn sub(mut self, s: impl Into<String>) -> Entry {
        self.sub = Some(s.into());
        self
    }
    pub fn note(mut self, s: impl Into<String>) -> Entry {
        self.note = Some(s.into());
        self
    }
    pub fn image(mut self, file: impl Into<String>) -> Entry {
        self.image = Some(file.into());
        self
    }
    pub fn mark(mut self, on: bool) -> Entry {
        self.mark = on;
        self
    }
    pub fn go(mut self, to: impl Into<String>) -> Entry {
        self.then = Some(Do::go(to));
        self
    }
    pub fn call(mut self, name: &str, args: Value) -> Entry {
        self.then = Some(Do::call(name, args));
        self
    }
}

/// 输入框要哪一种。出哪一种键盘看它。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    #[default]
    Text,
    Number,
    /// 屏上不显示，旁白里不念。
    Password,
}

/// 清单画成什么样。只有名字。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ListLook {
    /// 一条一行。
    #[default]
    Rows,
    /// 一格一张图，图下面是字（书的封面）。
    Covers,
}

/// 图标的名字。图标是系统画的，一种线条风格；app 只能选名字。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Icon {
    // 天气
    Sun,
    Moon,
    Cloud,
    PartlyCloudy,
    Rain,
    Snow,
    Thunder,
    Fog,
    Wind,
    // 常用
    Home,
    Bell,
    Clock,
    Calendar,
    Check,
    Plus,
    Person,
    Phone,
    Message,
    Heart,
    Star,
    Pill,
    List,
    Image,
    Mic,
    Lock,
    Location,
    Warning,
    Info,
}

/// 切换钮里的一个。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChoiceItem {
    pub label: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Do>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// 字号。从小到大；具体多大由主题和屏定。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Body,
    Large,
    Title,
    Huge,
}

/// 颜色。只有主题里的名字。
/// 红、橙、黄、绿是等级色：只用来说「多要紧」（严重、高、中、没事）。屏画的时候总带字或记号，不只靠颜色。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Ink,
    Soft,
    Faint,
    Accent,
    Green,
    Blue,
    Red,
    Orange,
    Yellow,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    None,
    Small,
    #[default]
    Normal,
    Large,
}

impl Node {
    pub fn col(items: Vec<Node>) -> Self {
        Node::Col { items, gap: Gap::Normal }
    }

    pub fn row(items: Vec<Node>) -> Self {
        Node::Row { items, gap: Gap::Normal }
    }

    pub fn text(s: impl Into<String>) -> Self {
        Node::Text { text: s.into(), size: Size::Body, tone: Tone::Ink, bold: false }
    }

    pub fn button(label: &str, key: &str) -> Self {
        Node::Button { label: label.into(), key: key.into(), primary: false, icon: None, then: None }
    }

    /// 去某一页的按钮。
    pub fn link(label: &str, to: impl Into<String>) -> Self {
        Node::Button { label: label.into(), key: String::new(), primary: false, icon: None, then: Some(Do::go(to)) }
    }

    /// 调一个能力的按钮。
    pub fn action(label: &str, name: &str, args: Value) -> Self {
        Node::Button { label: label.into(), key: String::new(), primary: false, icon: None, then: Some(Do::call(name, args)) }
    }

    /// 清单：一条一行。
    pub fn list(items: Vec<Entry>) -> Self {
        Node::List { items, look: ListLook::Rows, empty: None, unit: None }
    }

    /// 任务表：一件正在做的、分很多项的事。阶段用 `.stages`，计数用 `.counts`。
    pub fn run(rows: Vec<RunRow>) -> Self {
        Node::Run { stages: vec![], at: 0, part: 0.0, counts: vec![], rows }
    }

    /// 任务表的阶段：名字、现在第几个（从 0 数）、这个阶段做了多少（0 到 1）。
    pub fn stages(mut self, names: &[&str], now: usize, done: f32) -> Self {
        if let Node::Run { stages, at, part, .. } = &mut self {
            *stages = names.iter().map(|s| s.to_string()).collect();
            *at = now.min(names.len());
            *part = done.clamp(0.0, 1.0);
        }
        self
    }

    /// 任务表的计数：最多留四个。
    pub fn counts(mut self, c: Vec<Count>) -> Self {
        if let Node::Run { counts, .. } = &mut self {
            *counts = c.into_iter().take(4).collect();
        }
        self
    }

    /// 清单：一格一张图。
    pub fn covers(items: Vec<Entry>) -> Self {
        Node::List { items, look: ListLook::Covers, empty: None, unit: None }
    }

    /// 清单空着时写的那句话。
    pub fn empty(mut self, s: impl Into<String>) -> Self {
        if let Node::List { empty, .. } = &mut self {
            *empty = Some(s.into());
        }
        self
    }

    /// 清单数条目时用的量词：「本」「篇」。
    pub fn unit(mut self, u: impl Into<String>) -> Self {
        if let Node::List { unit, .. } = &mut self {
            *unit = Some(u.into());
        }
        self
    }

    /// 图：app 数据里的一个文件。
    pub fn image_file(file: impl Into<String>, alt: impl Into<String>) -> Self {
        Node::Image { file: Some(file.into()), mime: String::new(), data: String::new(), alt: alt.into(), size: Size::Body }
    }

    /// 图：直接带着字节。
    pub fn image_bytes(mime: &str, bytes: &[u8], alt: impl Into<String>) -> Self {
        Node::Image { file: None, mime: mime.into(), data: crate::card::base64_encode(bytes), alt: alt.into(), size: Size::Body }
    }

    /// 输入框：`name` 是按钮调能力时这个值用的参数名。
    pub fn input(name: impl Into<String>) -> Self {
        Node::Input { name: name.into(), kind: InputKind::Text, label: String::new(), value: String::new(), hint: String::new() }
    }

    /// 输入框要哪一种（文字、数字、密码）。
    pub fn kind(mut self, k: InputKind) -> Self {
        if let Node::Input { kind, .. } = &mut self {
            *kind = k;
        }
        self
    }

    /// 输入框现在的值。
    pub fn value(mut self, t: impl Into<String>) -> Self {
        if let Node::Input { value, .. } = &mut self {
            *value = t.into();
        }
        self
    }

    /// 输入框空着时写在格子里的浅字。
    pub fn hint(mut self, t: impl Into<String>) -> Self {
        if let Node::Input { hint, .. } = &mut self {
            *hint = t.into();
        }
        self
    }

    /// 长文字：`name` 说这是哪一段（哪一章），`paras` 是全部的段落，从第 `para` 段的第 `ch` 个字开始显示。
    pub fn long_text(name: impl Into<String>, paras: Vec<String>, para: u32, ch: u32) -> Self {
        Node::LongText { name: name.into(), paras, para, ch, title: None, before: None, after: None }
    }

    /// 长文字开头的标题。
    pub fn titled(mut self, t: impl Into<String>) -> Self {
        if let Node::LongText { title, .. } = &mut self {
            *title = Some(t.into());
        }
        self
    }

    /// 长文字：已经在开头还往前翻、已经到末尾还往后翻时做什么。
    pub fn edges(mut self, b: Option<Do>, a: Option<Do>) -> Self {
        if let Node::LongText { before, after, .. } = &mut self {
            *before = b;
            *after = a;
        }
        self
    }

    /// 按钮、清单的一条、开关：操作了以后做什么。
    pub fn then(mut self, d: Do) -> Self {
        if let Node::Button { then, .. } | Node::Item { then, .. } | Node::Switch { then, .. } = &mut self {
            *then = Some(d);
        }
        self
    }

    /// 一组切换钮：`(字, key)`，`on` 是选着的 key。
    pub fn choice(items: &[(&str, &str)], on: &str) -> Self {
        Node::Choice { items: items.iter().map(|(l, k)| ChoiceItem { label: l.to_string(), key: k.to_string(), then: None }).collect(), on: on.into() }
    }

    pub fn item(primary: impl Into<String>) -> Self {
        Node::Item { primary: primary.into(), secondary: None, badge: None, done: false, key: None, icon: None, then: None }
    }

    pub fn icon(icon: Icon) -> Self {
        Node::Icon { icon, size: Size::Body, tone: Tone::Ink }
    }

    pub fn tag(text: impl Into<String>) -> Self {
        Node::Tag { text: text.into(), tone: Tone::Ink, icon: None }
    }

    /// 进度条：`value` 从 0 到 1，超出的按两头算。
    pub fn progress(value: f32) -> Self {
        Node::Progress { value: value.clamp(0.0, 1.0), label: None }
    }

    pub fn switch(label: &str, key: &str, on: bool) -> Self {
        Node::Switch { label: label.into(), key: key.into(), on, then: None }
    }

    pub fn divider() -> Self {
        Node::Divider
    }

    pub fn group(title: Option<&str>, items: Vec<Node>) -> Self {
        Node::Group { title: title.map(Into::into), items }
    }

    pub fn fill() -> Self {
        Node::Fill
    }

    /// 行和列：东西之间空多少。
    pub fn gap(mut self, g: Gap) -> Self {
        if let Node::Col { gap, .. } | Node::Row { gap, .. } = &mut self {
            *gap = g;
        }
        self
    }

    pub fn size(mut self, s: Size) -> Self {
        if let Node::Text { size, .. } | Node::Icon { size, .. } | Node::Image { size, .. } = &mut self {
            *size = s;
        }
        self
    }

    pub fn tone(mut self, t: Tone) -> Self {
        if let Node::Text { tone, .. } | Node::Icon { tone, .. } | Node::Tag { tone, .. } = &mut self {
            *tone = t;
        }
        self
    }

    pub fn bold(mut self) -> Self {
        if let Node::Text { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }

    /// 按钮：画成实心的强调色。一排里第一个用。
    pub fn primary(mut self) -> Self {
        if let Node::Button { primary, .. } = &mut self {
            *primary = true;
        }
        self
    }

    pub fn secondary(mut self, s: impl Into<String>) -> Self {
        if let Node::Item { secondary, .. } = &mut self {
            *secondary = Some(s.into());
        }
        self
    }

    pub fn badge(mut self, s: impl Into<String>) -> Self {
        if let Node::Item { badge, .. } = &mut self {
            *badge = Some(s.into());
        }
        self
    }

    pub fn done(mut self) -> Self {
        if let Node::Item { done, .. } = &mut self {
            *done = true;
        }
        self
    }

    /// 按钮、清单的一条、小标签：前面带一个图标。
    pub fn with_icon(mut self, i: Icon) -> Self {
        if let Node::Button { icon, .. } | Node::Item { icon, .. } | Node::Tag { icon, .. } = &mut self {
            *icon = Some(i);
        }
        self
    }

    /// 进度条上面的字；输入框旁边的说明。
    pub fn label(mut self, s: impl Into<String>) -> Self {
        match &mut self {
            Node::Progress { label, .. } => *label = Some(s.into()),
            Node::Input { label, .. } => *label = s.into(),
            _ => {}
        }
        self
    }

    pub fn key(mut self, k: impl Into<String>) -> Self {
        if let Node::Item { key, .. } = &mut self {
            *key = Some(k.into());
        }
        self
    }

    fn lines(&self, out: &mut Vec<String>) {
        match self {
            Node::Col { items, .. } | Node::Row { items, .. } => items.iter().for_each(|n| n.lines(out)),
            Node::Group { title, items } => {
                out.extend(title.clone());
                items.iter().for_each(|n| n.lines(out));
            }
            Node::Text { text, .. } => out.push(text.clone()),
            Node::Item { primary, secondary, badge, .. } => {
                let mut s = primary.clone();
                for x in [secondary, badge].into_iter().flatten() {
                    s.push_str("  ");
                    s.push_str(x);
                }
                out.push(s);
            }
            Node::Button { label, .. } => out.push(format!("[{label}]")),
            Node::Tag { text, .. } => out.push(text.clone()),
            Node::Progress { value, label } => {
                let pct = format!("{}%", (value * 100.0).round() as i64);
                out.push(match label {
                    Some(l) => format!("{l}  {pct}"),
                    None => pct,
                })
            }
            Node::Switch { label, on, .. } => out.push(format!("[{label}：{}]", if *on { "开" } else { "关" })),
            Node::Choice { items, on } => {
                out.push(items.iter().map(|c| if c.key == *on { format!("[{}]", c.label) } else { c.label.clone() }).collect::<Vec<_>>().join(" / "))
            }
            Node::Icon { .. } | Node::Divider | Node::Fill => {}
            // 念阶段和计数，不念每一行（行多）。
            Node::Run { stages, at, part, counts, .. } => {
                match stages.get(*at) {
                    Some(st) => out.push(format!("{st}  {}%", (part * 100.0).round() as i64)),
                    None if !stages.is_empty() => out.push("做完了".into()),
                    None => {}
                }
                if !counts.is_empty() {
                    out.push(counts.iter().map(|c| format!("{} {}", c.n, c.label)).collect::<Vec<_>>().join(" · "));
                }
            }
            Node::List { items, empty, .. } => {
                if items.is_empty() {
                    out.extend(empty.clone());
                }
                for e in items {
                    let mut s = e.title.clone();
                    for x in [&e.sub, &e.note].into_iter().flatten() {
                        s.push_str("  ");
                        s.push_str(x);
                    }
                    out.push(s);
                }
            }
            Node::Image { alt, .. } => out.push(format!("（图：{alt}）")),
            Node::Input { kind, label, value, .. } => {
                let what = if label.is_empty() { "输入框" } else { label.as_str() };
                match (kind, value.is_empty()) {
                    (InputKind::Password, _) | (_, true) => out.push(format!("（{what}）")),
                    _ => out.push(format!("（{what}：{value}）")),
                }
            }
            // 长文字只读出现在显示的那一段：整章太长，agent 要全文该调能力。
            Node::LongText { paras, para, title, .. } => {
                out.extend(title.clone());
                out.extend(paras.get(*para as usize).cloned());
            }
        }
    }

    fn doings(&self, out: &mut Vec<(String, Do)>) {
        match self {
            Node::Col { items, .. } | Node::Row { items, .. } | Node::Group { items, .. } => items.iter().for_each(|n| n.doings(out)),
            Node::Button { label, then: Some(d), .. } | Node::Switch { label, then: Some(d), .. } => out.push((label.clone(), d.clone())),
            Node::Item { primary, then: Some(d), .. } => out.push((primary.clone(), d.clone())),
            Node::Choice { items, .. } => out.extend(items.iter().filter_map(|c| Some((c.label.clone(), c.then.clone()?)))),
            Node::List { items, .. } => out.extend(items.iter().filter_map(|e| Some((e.title.clone(), e.then.clone()?)))),
            _ => {}
        }
    }

    fn buttons(&self, out: &mut Vec<(String, String)>) {
        match self {
            Node::Col { items, .. } | Node::Row { items, .. } | Node::Group { items, .. } => items.iter().for_each(|n| n.buttons(out)),
            Node::Button { label, key, .. } | Node::Switch { label, key, .. } if !key.is_empty() => out.push((label.clone(), key.clone())),
            Node::Choice { items, .. } => out.extend(items.iter().map(|c| (c.label.clone(), c.key.clone()))),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_round_trips_and_reads_as_text() {
        let p = Page::new(
            "today",
            "今天的事情",
            Node::col(vec![
                Node::text("10月16日").size(Size::Large).bold(),
                Node::group(None, vec![Node::item("08:00  吃药").secondary("妈妈").badge("待提醒").key("r1")]),
                Node::fill(),
                Node::row(vec![Node::button("我的备忘", "notes").primary(), Node::button("我的闹钟", "alarms")]),
            ]),
        );
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains(r#""el":"item""#) && s.contains(r#""ref":"today""#), "{s}");
        let back: Page = serde_json::from_str(&s).unwrap();
        assert_eq!(back, p);
        assert_eq!(p.lines(), vec!["今天的事情", "10月16日", "08:00  吃药  妈妈  待提醒", "[我的备忘]", "[我的闹钟]"]);
        assert_eq!(p.buttons(), vec![("我的备忘".to_string(), "notes".to_string()), ("我的闹钟".to_string(), "alarms".to_string())]);
        assert!(!s.contains("parent") && !s.contains("state") && !s.contains("then"), "没写的新字段不出现：旧的系统读得了 {s}");
        // 没写的字段取默认：app 可以只写最少的。
        let n: Node = serde_json::from_str(r#"{"el":"text","text":"hi"}"#).unwrap();
        assert_eq!(n, Node::text("hi"));
    }

    #[test]
    fn icons_and_small_controls_round_trip() {
        let p = Page::new(
            "now",
            "天气",
            Node::col(vec![
                Node::icon(Icon::PartlyCloudy).size(Size::Huge).tone(Tone::Accent),
                Node::tag("下雨 70%").tone(Tone::Blue).with_icon(Icon::Rain),
                Node::divider(),
                Node::progress(1.4).label("电量"),
                Node::switch("早上提醒", "morning", true),
                Node::button("打电话", "call").with_icon(Icon::Phone),
            ]),
        );
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains(r#""icon":"partly_cloudy""#), "{s}");
        assert_eq!(serde_json::from_str::<Page>(&s).unwrap(), p);
        assert_eq!(p.lines(), vec!["天气", "下雨 70%", "电量  100%", "[早上提醒：开]", "[打电话]"]);
        assert_eq!(p.buttons().len(), 2);
    }

    #[test]
    fn address_parses_and_writes_back() {
        let a = Address::parse("weread/reader?book=12&ch=3");
        assert_eq!((a.app.as_str(), a.page.as_str(), a.get("book"), a.get("ch")), ("weread", "reader", Some("12"), Some("3")));
        assert_eq!(a.to_string(), "weread/reader?book=12&ch=3");
        assert_eq!(a.tail(), "reader?book=12&ch=3");
        // 只有 app 的名字：入口。
        let e = Address::parse("weread");
        assert_eq!((e.app.as_str(), e.page.as_str()), ("weread", ""));
        assert_eq!(e.to_string(), "weread");
        // 页里写的地址：没有 app 的名字就是自己的页。
        assert_eq!(Address::resolve("weread", "shelf").to_string(), "weread/shelf");
        assert_eq!(Address::resolve("weread", "list/today").to_string(), "list/today");
        // 参数里的符号编码，汉字留着。
        let b = Address::new("note").with("t", "a/b?c=d&e 书");
        assert_eq!(b.tail(), "note?t=a%2Fb%3Fc%3Dd%26e%20书");
        assert_eq!(Address::local(&b.tail()).get("t"), Some("a/b?c=d&e 书"));
        assert_eq!(Address::resolve("x", &b.tail()).app, "x", "参数里编过码的斜杠不算 app 的名字");
    }

    #[test]
    fn input_round_trips_and_password_is_not_read() {
        let p = Page::new(
            "search",
            "搜索",
            Node::col(vec![
                Node::input("q").label("书名").value("xiaowangzi").hint("书名或作者"),
                Node::input("pin").kind(InputKind::Password).label("口令").value("1234"),
                Node::input("n").kind(InputKind::Number),
            ]),
        );
        let back: Page = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        let lines = p.lines().join("\n");
        assert!(lines.contains("（书名：xiaowangzi）"), "{lines}");
        assert!(lines.contains("（口令）") && !lines.contains("1234"), "{lines}");
        assert!(lines.contains("（输入框）"), "{lines}");
        // 旧的系统不认识的字段不写：空的说明、空的值不进 JSON。
        let v = serde_json::to_value(Node::input("n")).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 3, "{v}");
    }

    #[test]
    fn new_controls_round_trip_and_read() {
        use serde_json::json;
        let p = Page::new(
            "reader?book=1",
            "朝花夕拾",
            Node::col(vec![
                Node::long_text("c6", vec!["第一段。".into(), "第二段。".into()], 1, 0).titled("从百草园到三味书屋").edges(None, Some(Do::call("weread.next", json!({ "book": "1" })))),
                Node::covers(vec![Entry::new("呐喊").sub("鲁迅").note("81%").image("cover-2.jpg").go("reader?book=2")]),
                Node::list(vec![]).empty("书架是空的。"),
                Node::image_bytes("image/png", b"x", "登录的二维码"),
                Node::link("目录", "toc?book=1"),
            ]),
        )
        .with_parent("shelf")
        .bare()
        .hand(vec![Node::link("目录", "toc?book=1"), Node::progress(0.37).label("第 6 篇，共 10 篇")])
        .with_state(PageState::Waiting { text: "在取下一章".into() });
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains(r#""el":"long_text""#) && s.contains(r#""do":"go""#) && s.contains(r#""is":"waiting""#), "{s}");
        assert_eq!(serde_json::from_str::<Page>(&s).unwrap(), p);
        assert_eq!(p.lines(), vec!["朝花夕拾", "从百草园到三味书屋", "第二段。", "呐喊  鲁迅  81%", "书架是空的。", "（图：登录的二维码）", "[目录]"]);
        let d = p.doings();
        assert_eq!(d.len(), 3, "{d:?}");
        assert_eq!(d[0], ("呐喊".to_string(), Do::go("reader?book=2")));
        assert!(Page::waiting("书架", "在取").is_empty());
    }
    #[test]
    fn run_roundtrips_and_speaks_stage_and_counts() {
        let n = Node::run(vec![RunRow::new("主路由器").note("严重 1").state(RunState::Problem).tone(Tone::Red), RunRow::new("打印机").state(RunState::Doing)])
            .stages(&["找设备", "看端口", "细看"], 1, 0.62)
            .counts((0..6).map(|i| Count::new(i, "台")).collect());
        let j = serde_json::to_value(&n).unwrap();
        assert_eq!((j["el"].as_str(), j["rows"][0]["state"].as_str(), j["counts"].as_array().map(Vec::len)), (Some("run"), Some("problem"), Some(4)));
        assert_eq!(serde_json::from_value::<Node>(j).unwrap(), n);
        let mut out = vec![];
        n.lines(&mut out);
        assert_eq!(out, ["看端口  62%", "0 台 · 1 台 · 2 台 · 3 台"]);
    }

}
