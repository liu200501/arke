// Windows 原生资源管理器样式 · 原生 GPUI 原型（复用 Arke 的 gpui-pre 0.3.14）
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

// 实机几何（屏幕像素，窗口 1920x1020，DPI 100%）
const ROW_H: f32 = 37.0;
const HI_H: f32 = 31.0;
const HI_W: f32 = 747.0;
const HEADER_H: f32 = 41.0;
const W_NAME: f32 = 321.0;
const W_DATE: f32 = 180.0;
const W_TYPE: f32 = 150.0;
const W_SIZE: f32 = 100.0;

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

#[derive(Clone, Copy)]
struct Palette {
    title: gpui::Rgba,
    address: gpui::Rgba,
    surface: gpui::Rgba,
    preview: gpui::Rgba,
    status: gpui::Rgba,
    head_rule: gpui::Rgba,
    col_sep: gpui::Rgba,
    head_hover: gpui::Rgba,
    row: gpui::Rgba,
    hover: gpui::Rgba,
    selected: gpui::Rgba,
    selected_border: gpui::Rgba,
    text: gpui::Rgba,
    text_sub: gpui::Rgba,
    menu_bg: gpui::Rgba,
    menu_border: gpui::Rgba,
    menu_hover: gpui::Rgba,
    menu_hover_rule: gpui::Rgba,
}

struct Proto {
    dark: bool,
    sort: Col,
    selected: Vec<usize>,
    hover: Option<usize>,
    dropdown: bool,
    menu_hover: Option<usize>,
    checked: Vec<usize>,
    focus: FocusHandle,
}

impl Proto {
    fn palette(&self) -> Palette {
        if self.dark {
            Palette {
                title: hex(0x202020), address: hex(0x383838), surface: hex(0x191919),
                preview: hex(0x222222), status: hex(0x1c1c1c),
                head_rule: hex(0x3a3a3a), col_sep: hex(0x636363), head_hover: hex(0x434343),
                row: hex(0x191919), hover: hex(0x4d4d4d), selected: hex(0x505050),
                selected_border: hex(0xc3c3c3),
                text: hex(0xffffff), text_sub: hex(0xffffff),
                menu_bg: hex(0xf9f9f9), menu_border: hex(0x646464),
                menu_hover: hex(0xc7e3fa), menu_hover_rule: hex(0x0078d4),
            }
        } else {
            Palette {
                title: hex(0xe8e8e8), address: hex(0xfdfdfd), surface: hex(0xffffff),
                preview: hex(0xf9f9f9), status: hex(0xffffff),
                head_rule: hex(0xd6d6d6), col_sep: hex(0xe5e5e5), head_hover: hex(0xd9ebf9),
                row: hex(0xffffff), hover: hex(0xe5f3ff), selected: hex(0xcce8ff),
                selected_border: hex(0x000000),
                text: hex(0x000000), text_sub: hex(0x000000),
                menu_bg: hex(0xf9f9f9), menu_border: hex(0x646464),
                menu_hover: hex(0xc7e3fa), menu_hover_rule: hex(0x0078d4),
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
                        if this.selected.contains(&i) {
                            this.selected.retain(|&x| x != i);
                        } else {
                            this.selected.push(i);
                        }
                    } else {
                        this.selected = vec![i];
                    }
                    this.dropdown = false;
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.hover != Some(i) {
                        this.hover = Some(i);
                        cx.notify();
                    }
                }));
            if is_sel {
                band = band.border_1().border_color(p.selected_border);
            }
            let cell = |w: f32, text: &str, end: bool, sub: bool| {
                let mut d = div()
                    .w(px(w))
                    .flex_none()
                    .h_full()
                    .flex()
                    .items_center()
                    .px(px(11.))
                    .text_size(px(12.))
                    .text_color(if sub { p.text_sub } else { p.text })
                    .child(SharedString::from(text.to_owned()));
                if end { d = d.justify_end(); }
                d
            };
            rows = rows.child(
                div().w(px(HI_W)).h(px(ROW_H)).flex_none().flex().flex_col()
                    .child(band
                        .child(cell(W_NAME - 1., item.0, false, false))
                        .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                        .child(cell(W_DATE - 1., item.1, false, true))
                        .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                        .child(cell(W_TYPE - 1., item.2, false, true))
                        .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                        .child(cell(W_SIZE - 1., item.3, true, true)))
                    .child(div().h(px(6.)).flex_none().bg(p.surface))
            );
        }

        let hcell = |col: Col, w: f32, label: &str, dropdown: bool| {
            let mut d = div()
                .w(px(w))
                .flex_none()
                .h(px(HEADER_H))
                .flex()
                .items_center()
                .px(px(11.))
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(p.text)
                .cursor_pointer()
                .on_mouse_move(cx.listener(|this: &mut Self, _, _, cx| {
                    if this.hover != None { this.hover = None; cx.notify(); }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, _, _, cx| {
                    this.sort = col;
                    if dropdown { this.dropdown = !this.dropdown; } else { this.dropdown = false; }
                    cx.notify();
                }))
                .child(SharedString::from(label.to_owned()));
            if self.sort == col {
                d = d.child(SharedString::from("▲"));
            }
            if dropdown {
                d = d.child(div().ml_auto().text_size(px(10.)).child("⌄"));
            }
            d
        };

        let mut menu = div()
            .w(px(366.))
            .flex_none()
            .bg(p.menu_bg)
            .border_1()
            .border_color(p.menu_border)
            .flex()
            .flex_col();
        for (j, t) in TYPES.iter().enumerate() {
            let on = self.menu_hover == Some(j);
            let checked = self.checked.contains(&j);
            let mut row = div()
                .id(("menu", j))
                .h(px(25.))
                .flex_none()
                .flex()
                .items_center()
                .px(px(8.))
                .gap(px(7.))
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
                    .border_1().border_color(hex(0x626262))
                    .bg(hex(0xf3f3f3))
                    .flex().items_center().justify_center()
                    .child(if checked { "✓" } else { "" }))
                .child(div().text_size(px(12.)).text_color(hex(0x000000))
                    .child(SharedString::from((*t).to_owned())));
            if on {
                row = row.border_1().border_color(p.menu_hover_rule);
            }
            menu = menu.child(row);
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
            .size_full()
            .bg(p.surface)
            .flex()
            .flex_col()
            .child(div().h(px(44.)).flex_none().bg(p.title).flex().items_center().px(px(16.))
                .text_size(px(12.)).text_color(p.text)
                .child("Everything"))
            .child(div().h(px(44.)).flex_none().bg(p.address).flex().items_center().px(px(16.))
                .text_size(px(12.)).text_color(p.text)
                .child("此电脑  >  本地磁盘 (D:)  >  Everything")
                .child(div().ml_auto().px(px(10.)).py(px(3.)).cursor_pointer()
                    .bg(p.address)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this: &mut Self, _, _, cx| {
                        this.dark = !this.dark; cx.notify();
                    }))
                    .child(if self.dark { "深色" } else { "浅色" })))
            .child(div().h(px(44.)).flex_none().bg(p.surface).flex().items_center().px(px(16.))
                .gap(px(14.)).text_size(px(12.)).text_color(p.text)
                .child("新建   剪切   复制   粘贴   重命名   删除   排序   查看")
                .child(div().ml_auto().child("详细信息")))
            .child(div().flex_1().flex().flex_col()
                .child(div().h(px(1.)).flex_none().bg(p.head_rule))
                .child(
                    div().relative().flex().flex_col()
                        .child(
                            div().h(px(HEADER_H)).flex_none()
                                .w(px(HI_W + 4.)).flex()
                                .child(hcell(Col::Name, W_NAME, "名称", false))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none())
                                .child(hcell(Col::Date, W_DATE, "修改日期", false))
                                .child(div().w(px(1.)).h_full().bg(p.col_sep).flex_none()))
                        .child(
                            div().absolute().top_0().left_0()
                                .ml(px(W_NAME + W_DATE + 2.))
                                .mt(px(HEADER_H + 1.))
                                .child(if self.dropdown { menu } else { div() }))
                )
                .child(rows)
                .child(div().flex_1().bg(p.surface)))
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
                    gpui::Size { width: px(1400.), height: px(900.) },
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
                dropdown: false,
                menu_hover: None,
                checked: vec![],
                focus: cx.focus_handle(),
            }),
        ).unwrap();
    });
}
