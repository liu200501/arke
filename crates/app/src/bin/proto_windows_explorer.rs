// Windows 原生资源管理器样式 · 原生 GPUI 原型 v2（完整窗口结构，Arke gpui-pre 0.3.14）
// 全部颜色与几何来自本机资源管理器深浅两套主题逐像素测量。

use gpui::{
    App, Bounds, Context, FocusHandle, MouseButton, Render, SharedString, Window, WindowOptions,
    actions, div, prelude::*, px, rgb,
};
use gpui_platform::application;

actions!(proto_win, [ToggleTheme, ToggleDropdown, CloseDropdown]);

fn hex(v: u32) -> gpui::Rgba {
    rgb(v)
}

// 实机几何（1920x1020，DPI 100%）
const TITLE_H: f32 = 51.0;
const ADDR_H: f32 = 60.0;
const CMD_H: f32 = 57.0;
const HEAD_RULE: f32 = 1.0;
const HEADER_H: f32 = 41.0;
const ROW_H: f32 = 37.0;
const HI_H: f32 = 31.0;
const HI_W: f32 = 747.0;
const LIST_PAD: f32 = 18.0;
const SIDEBAR_W: f32 = 272.0;
const PREVIEW_W: f32 = 384.0;
const STATUS_H: f32 = 40.0;

// 列宽与分隔线：321+1+179+1+149+1+95 = 747
const W_NAME: f32 = 321.0;
const W_DATE: f32 = 179.0;
const W_TYPE: f32 = 149.0;
const W_SIZE: f32 = 95.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Col { Name, Date, Type, Size }

const TYPES: &[&str] = &[
    "ARKE-BACKUP 文件",
    "Comma Separated Values 源文件",
    "Data Base File",
    "JSON 文件",
    "LNG 文件",
    "TXT 文件",
    "WinRAR ZIP 压缩文件",
    "配置设置",
    "文件夹",
    "应用程序",
];

const ITEMS: &[(&str, &str, &str, &str)] = &[
    ("Everything.Server-1.0.4.5.x64", "2026/12/03 00:42", "文件夹", ""),
    ("Plugins", "2026/12/03 00:43", "文件夹", ""),
    ("Bookmarks.backup.csv", "2026/11/21 00:13", "Comma Separat...", "1 KB"),
    ("Bookmarks.csv", "2026/12/07 23:00", "Comma Separat...", "1 KB"),
    ("Bookmarks-1.5a.csv", "2026/11/21 00:13", "Comma Separat...", "1 KB"),
    ("ES-1.1.0.27.zip", "2026/12/12 19:14", "WinRAR ZIP 压缩...", "84 KB"),
    ("Everything.backup.db", "2026/12/29 21:41", "Data Base File", "213,732 KB"),
    ("Everything.backup.ini", "2026/12/29 21:41", "配置设置", "117 KB"),
    ("Everything.db", "2026/12/30 04:03", "Data Base File", "209,148 KB"),
    ("Everything.exe", "2026/10/15 01:16", "应用程序", "5,026 KB"),
    ("Everything.ini", "2026/12/30 22:14", "配置设置", "117 KB"),
    ("Everything.ini.arke-backup", "2026/12/30 04:02", "ARKE-BACKUP ...", "117 KB"),
    ("Everything.lng", "2026/10/03 05:43", "LNG 文件", "1,360 KB"),
    ("Everything-1.5a.backup.db", "2026/12/29 06:20", "Data Base File", "102,115 KB"),
    ("Everything-1.5a.db", "2026/12/29 21:44", "Data Base File", "102,115 KB"),
    ("Everything-1.5a.ini", "2026/12/29 21:44", "配置设置", "106 KB"),
    ("Everything64.exe", "2023/09/07 15:06", "应用程序", "4,768 KB"),
    ("Everything自己的备份版本.zip", "2026/08/26 20:55", "WinRAR ZIP 压缩...", "176,265 KB"),
    ("Filters.backup.csv", "2026/12/15 14:25", "Comma Separat...", "3 KB"),
    ("Filters.csv", "2026/12/19 03:06", "Comma Separat...", "3 KB"),
    ("Filters-1.5a.csv", "2026/08/23 03:56", "Comma Separat...", "3 KB"),
];

const SIDEBAR: &[&str] = &[
    "图片", "音乐", "视频", "天籁一也 - 录播", "douyinlive - 无cooki...",
    "douyinlive [hevc] G...", "Capture", "tools", "MyGo-PC", "电脑转笔记本",
    "liu200501-GitHub", "openlist", "motrix_down", "待上传", "magpie-all",
    "MyGo", "【Mydouyin】", "荣耀X30", "荣耀平板X9", "此电脑",
    "本地磁盘 (C:)", "本地磁盘 (D:)", "新加卷 (E:)", "网络",
];

#[derive(Clone, Copy)]
struct Palette {
    title: gpui::Rgba,
    title_rule: gpui::Rgba,
    addr: gpui::Rgba,
    addr_rule: gpui::Rgba,
    surface: gpui::Rgba,
    preview: gpui::Rgba,
    status: gpui::Rgba,
    status_rule: gpui::Rgba,
    head_rule: gpui::Rgba,
    col_sep: gpui::Rgba,
    head_hover: gpui::Rgba,
    scroll_track: gpui::Rgba,
    scroll_thumb: gpui::Rgba,
    side_border: gpui::Rgba,
    side_sel: gpui::Rgba,
    row: gpui::Rgba,
    hover: gpui::Rgba,
    selected: gpui::Rgba,
    selected_border: gpui::Rgba,
    text: gpui::Rgba,
    menu_bg: gpui::Rgba,
    menu_border: gpui::Rgba,
    menu_hover: gpui::Rgba,
    menu_hover_rule: gpui::Rgba,
    cb_border: gpui::Rgba,
    cb_bg: gpui::Rgba,
    cb_check: gpui::Rgba,
    folder_icon: gpui::Rgba,
}

struct Proto {
    dark: bool,
    sort: Col,
    selected: Vec<usize>,
    hover: Option<usize>,
    head_hover: Option<Col>,
    dropdown: bool,
    menu_hover: Option<usize>,
    checked: Vec<usize>,
    focus: FocusHandle,
}

impl Proto {
    fn palette(&self) -> Palette {
        if self.dark {
            Palette {
                title: hex(0x202020), title_rule: hex(0x2c2c2c),
                addr: hex(0x383838), addr_rule: hex(0x2c2c2c),
                surface: hex(0x191919), preview: hex(0x222222),
                status: hex(0x1c1c1c), status_rule: hex(0x343435),
                head_rule: hex(0x3a3a3a), col_sep: hex(0x636363),
                head_hover: hex(0x434343),
                scroll_track: hex(0x171717), scroll_thumb: hex(0x959595),
                side_border: hex(0x202020), side_sel: hex(0x333333),
                row: hex(0x191919), hover: hex(0x4d4d4d), selected: hex(0x505050),
                selected_border: hex(0xc3c3c3),
                text: hex(0xffffff),
                menu_bg: hex(0xf9f9f9), menu_border: hex(0x646464),
                menu_hover: hex(0xc7e3fa), menu_hover_rule: hex(0x0078d4),
                cb_border: hex(0x626262), cb_bg: hex(0xf3f3f3), cb_check: hex(0x005fb8),
                folder_icon: hex(0x3fcff6),
            }
        } else {
            Palette {
                title: hex(0xe8e8e8), title_rule: hex(0xdadada),
                addr: hex(0xfdfdfd), addr_rule: hex(0xf8f8f8),
                surface: hex(0xffffff), preview: hex(0xf9f9f9),
                status: hex(0xffffff), status_rule: hex(0x383839),
                head_rule: hex(0xd6d6d6), col_sep: hex(0xe5e5e5),
                head_hover: hex(0xd9ebf9),
                scroll_track: hex(0xf0f0f0), scroll_thumb: hex(0x858585),
                side_border: hex(0xffffff), side_sel: hex(0xd9d9d9),
                row: hex(0xffffff), hover: hex(0xe5f3ff), selected: hex(0xcce8ff),
                selected_border: hex(0x000000),
                text: hex(0x000000),
                menu_bg: hex(0xf9f9f9), menu_border: hex(0x646464),
                menu_hover: hex(0xc7e3fa), menu_hover_rule: hex(0x0078d4),
                cb_border: hex(0x626262), cb_bg: hex(0xf3f3f3), cb_check: hex(0x005fb8),
                folder_icon: hex(0x3fcff6),
            }
        }
    }

    fn type_index(&self, t: &str) -> usize {
        if t.starts_with("文件夹") { 8 }
        else if t.starts_with("应用程序") { 9 }
        else if t.starts_with("ARKE-BACKUP") { 0 }
        else if t.starts_with("Comma") { 1 }
        else if t.starts_with("Data Base") { 2 }
        else if t.starts_with("JSON") { 3 }
        else if t.starts_with("LNG") { 4 }
        else if t.starts_with("TXT") { 5 }
        else if t.starts_with("WinRAR") { 6 }
        else { 7 }
    }
}

impl Render for Proto {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let mut items: Vec<(usize, &'static (&str, &str, &str, &str))> = ITEMS.iter().enumerate().collect();
        if !self.checked.is_empty() {
            items.retain(|(_, it)| self.checked.contains(&self.type_index(it.2)));
        }
        match self.sort {
            Col::Name => items.sort_by(|a, b| a.1 .0.cmp(b.1 .0)),
            Col::Date => items.sort_by(|a, b| a.1 .1.cmp(b.1 .1)),
            Col::Type => items.sort_by(|a, b| a.1 .2.cmp(b.1 .2)),
            Col::Size => {}
        }

        let mut rows = div().flex().flex_col();
        for (i, item) in items {
            let is_sel = self.selected.contains(&i);
            let is_hov = self.hover == Some(i);
            let fill = if is_sel { p.selected }
                else if is_hov { p.hover }
                else { p.row };
            let mut band = div()
                .id(("row", i))
                .relative()
                .w(px(HI_W))
                .h(px(HI_H))
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(fill)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, ev: &gpui::MouseDownEvent, _, cx| {
                    if ev.modifiers.shift || ev.modifiers.control {
                        if this.selected.contains(&i) { this.selected.retain(|&x| x != i); }
                        else { this.selected.push(i); }
                    } else {
                        this.selected = vec![i];
                    }
                    this.dropdown = false;
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.hover != Some(i) { this.hover = Some(i); cx.notify(); }
                }));
            if is_sel {
                band = band.border_1().border_color(p.selected_border);
            }
            let cell = |w: f32, text: &str, end: bool| {
                let mut d = div()
                    .w(px(w)).flex_none().h_full().flex().items_center()
                    .px(px(11.)).text_size(px(12.)).text_color(p.text)
                    .child(SharedString::from(text.to_owned()));
                if end { d = d.justify_end(); }
                d
            };
            rows = rows.child(
                div().w(px(HI_W)).h(px(ROW_H)).flex_none().flex().flex_col()
                    .child(band
                        .child(cell(W_NAME, item.0, false))
                        .child(cell(W_DATE, item.1, false))
                        .child(cell(W_TYPE, item.2, false))
                        .child(cell(W_SIZE, item.3, true)))
                    .child(div().h(px(ROW_H - HI_H)).flex_none().bg(p.surface))
            );
        }

        let hcell = |col: Col, w: f32, label: &str, dropdown: bool| {
            let hovered = self.head_hover == Some(col);
            let mut d = div()
                .w(px(w)).flex_none().h(px(HEADER_H))
                .bg(if hovered { p.head_hover } else { p.surface })
                .flex().items_center().px(px(11.)).gap(px(6.))
                .text_size(px(12.)).text_color(p.text).cursor_pointer()
                .on_mouse_move(cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.head_hover != Some(col) || this.hover.is_some() {
                        this.head_hover = Some(col);
                        this.hover = None;
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, _, _, cx| {
                    this.sort = col;
                    if dropdown { this.dropdown = !this.dropdown; } else { this.dropdown = false; }
                    cx.notify();
                }))
                .child(SharedString::from(label.to_owned()));
            if self.sort == col { d = d.child(SharedString::from("▲")); }
            if dropdown { d = d.child(div().ml_auto().text_size(px(10.)).child("⌄")); }
            d
        };

        let mut menu = div()
            .w(px(366.)).flex_none().bg(p.menu_bg)
            .border_1().border_color(p.menu_border)
            .flex().flex_col();
        for (j, t) in TYPES.iter().enumerate() {
            let on = self.menu_hover == Some(j);
            let checked = self.checked.contains(&j);
            let mut row = div()
                .id(("menu", j))
                .h(px(25.)).flex_none().flex().items_center().px(px(8.)).gap(px(7.))
                .cursor_pointer()
                .bg(if on { p.menu_hover } else { p.menu_bg })
                .on_mouse_move(cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.menu_hover != Some(j) { this.menu_hover = Some(j); cx.notify(); }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.checked.contains(&j) { this.checked.retain(|&x| x != j); }
                    else { this.checked.push(j); }
                    cx.notify();
                }))
                .child(div().w(px(13.)).h(px(13.)).flex_none()
                    .border_1().border_color(p.cb_border).bg(p.cb_bg)
                    .flex().items_center().justify_center()
                    .child(if checked { "✓" } else { "" }))
                .child(div().w(px(16.)).h(px(14.)).flex_none().bg(p.folder_icon))
                .child(div().text_size(px(12.)).text_color(hex(0x000000))
                    .child(SharedString::from((*t).to_owned())));
            if on { row = row.border_1().border_color(p.menu_hover_rule); }
            menu = menu.child(row);
        }

        let mut sidebar = div().w(px(SIDEBAR_W - 10.)).flex_none().h_full()
            .bg(p.surface).flex().flex_col();
        for (k, name) in SIDEBAR.iter().enumerate() {
            let on = k == 21;
            let bg = if on { p.side_sel } else { p.surface };
            sidebar = sidebar.child(
                div().h(px(30.)).flex_none().flex().items_center().px(px(14.))
                    .bg(bg).text_size(px(12.)).text_color(p.text)
                    .child(SharedString::from((*name).to_owned()))
            );
        }

        div()
            .id("proto-win")
            .track_focus(&self.focus)
            .key_context("ProtoWin")
            .on_action(cx.listener(|this: &mut Self, _: &ToggleTheme, _, cx| {
                this.dark = !this.dark; cx.notify();
            }))
            .on_action(cx.listener(|this: &mut Self, _: &CloseDropdown, _, cx| {
                this.dropdown = false; cx.notify();
            }))
            .size_full().bg(p.surface).flex().flex_col()
            .child(div().h(px(TITLE_H)).flex_none().bg(p.title)
                .flex().items_center().px(px(16.))
                .text_size(px(12.)).text_color(p.text)
                .child("Everything")
                .child(div().ml_auto().text_size(px(12.)).child("—   □   ×")))
            .child(div().h(px(1.)).flex_none().bg(p.title_rule))
            .child(div().h(px(ADDR_H)).flex_none().bg(p.addr_rule)
                .flex().items_center().px(px(14.))
                .child(div().h(px(40.)).w_full().bg(p.addr)
                    .flex().items_center().px(px(12.))
                    .text_size(px(12.)).text_color(p.text)
                    .child("此电脑  >  本地磁盘 (D:)  >  Everything")
                    .child(div().ml_auto().px(px(10.)).py(px(3.)).cursor_pointer().bg(p.title_rule)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this: &mut Self, _, _, cx| {
                            this.dark = !this.dark; cx.notify();
                        }))
                        .child(if self.dark { "深色" } else { "浅色" }))))
            .child(div().h(px(1.)).flex_none().bg(p.col_sep))
            .child(div().h(px(CMD_H)).flex_none().bg(p.surface)
                .flex().items_center().px(px(16.)).gap(px(14.))
                .text_size(px(12.)).text_color(p.text)
                .child("新建   剪切   复制   粘贴   重命名   删除   排序   查看")
                .child(div().ml_auto().child("详细信息")))
            .child(div().h(px(HEAD_RULE)).flex_none().bg(p.head_rule))
            .child(div().flex_1().flex().flex_row()
                .child(sidebar)
                .child(div().w(px(10.)).flex_none().bg(p.scroll_track).flex().justify_center().pt(px(180.))
                    .child(div().w(px(3.)).h(px(80.)).bg(p.scroll_thumb)))
                .child(div().w(px(1.)).flex_none().bg(p.side_border))
                .child(
                    div().flex_1().relative().flex().flex_col()
                        .child(
                            div().h(px(HEADER_H)).flex_none().flex()
                                .child(div().w(px(LIST_PAD)).flex_none().h_full().bg(p.surface))
                                .child(hcell(Col::Name, W_NAME, "名称", false))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                                .child(hcell(Col::Date, W_DATE, "修改日期", false))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                                .child(hcell(Col::Type, W_TYPE, "类型", true))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                                .child(hcell(Col::Size, W_SIZE + 5., "大小", false))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                        )
                        .child(div().absolute().top_0().left_0()
                            .ml(px(LIST_PAD + 632.))
                            .mt(px(HEADER_H + 1.))
                            .child(if self.dropdown { menu } else { div() }))
                        .child(div().flex_1().flex().flex_row()
                            .child(div().flex_1().flex().flex_col()
                                .child(div().w(px(HI_W)).flex_none().child(rows))
                                .child(div().flex_1().bg(p.surface)))
                            .child(div().w(px(10.)).flex_none().bg(p.scroll_track).flex().justify_center().pt(px(200.))
                                .child(div().w(px(3.)).h(px(90.)).bg(p.scroll_thumb))))
                )
                .child(div().w(px(2.)).flex_none().bg(p.side_border))
                .child(div().w(px(10.)).flex_none().bg(p.scroll_track).flex().justify_center().pt(px(200.))
                    .child(div().w(px(3.)).h(px(60.)).bg(p.scroll_thumb)))
                .child(div().w(px(1.)).flex_none().bg(p.side_border))
                .child(div().w(px(PREVIEW_W)).flex_none().h_full().bg(p.preview)
                    .flex().flex_col().px(px(24.)).pt(px(100.))
                    .text_size(px(12.)).text_color(p.text)
                    .child(div().w(px(72.)).h(px(90.)).bg(p.surface))
                    .child(div().pt(px(60.)).child("Everything (31 个项目)")))
            )
            .child(div().h(px(STATUS_H)).flex_none().bg(p.status)
                .flex().items_center().px(px(16.))
                .text_size(px(12.)).text_color(p.text)
                .child("31 个项目"))
            .child(div().h(px(1.)).flex_none().bg(p.status_rule))
    }
}

fn main() {
    let app = application().with_quit_mode(gpui::QuitMode::Explicit);
    app.run(move |cx: &mut App| {
        cx.bind_keys(vec![
            gpui::KeyBinding::new("escape", CloseDropdown, None),
            gpui::KeyBinding::new("t", ToggleTheme, None),
        ]);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                    None,
                    gpui::Size { width: px(1920.), height: px(1020.) },
                    cx,
                ))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(SharedString::from("Windows 原生资源管理器样式 · GPUI 原生原型")),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Proto {
                dark: true,
                sort: Col::Name,
                selected: vec![],
                hover: None,
                head_hover: None,
                dropdown: false,
                menu_hover: None,
                checked: vec![],
                focus: cx.focus_handle(),
            }),
        ).unwrap();
    });
}
