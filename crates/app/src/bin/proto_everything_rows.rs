// Everything 交错行颜色 · 原生 GPUI 原型（复用 Arke 的 gpui-pre 0.3.14）
// 所有颜色与几何来自 Everything.exe 1.5.0.1424b 实机逐像素测量。

use gpui::{
    App, Application, Bounds, Context, FocusHandle, MouseButton, MouseDownEvent,
    MouseMoveEvent, Render, SharedString, Window, WindowOptions, actions, div, point, prelude::*,
    px, rgb,
};
use gpui_platform::application;

actions!(proto, [ToggleTheme, SortByName, SortByPath, SortBySize, SortByLen]);

fn hex(v: u32) -> gpui::Rgba {
    rgb(v)
}

const ITEMS: &[(&str, &str, &str, &str)] = &[
    ("huncrow-settings-backup-before-vsco…", r"D:\UserMoved\doubao_cli\agent_mode\2772288924037995\…", "2.46 KB", ""),
    ("huncrow-settings-backup-before-vsco…", r"C:\Users\Monne\AppData\Local\doubao_cli\agent_mode\277…", "2.46 KB", ""),
    ("huncrow-settings-backup.json", r"D:\UserMoved\doubao_cli\agent_mode\2772288924037995\…", "2.46 KB", ""),
    ("huncrow-settings-backup.json", r"C:\Users\Monne\AppData\Local\doubao_cli\agent_mode\277…", "2.46 KB", ""),
    ("huncrow-自定义.json", r"C:\Users\Monne\AppData\Roaming\Huncrow\themes", "2.44 KB", ""),
    ("huncrow-自定义.json", r"C:\$Recycle.Bin\S-1-5-21-3019419482-1564530603-18091991…", "2.44 KB", ""),
    ("Huncrow待办.md", r"D:\tools\MyGo\【MD】\arcmd\spaces\mywifetqyy\MyGo\编…", "1.67 KB", ""),
    ("Product teaser.mp4", r"D:\Studio\Exports\Video", "17 MB", "01:42"),
    ("Brand film 4K.mov", r"D:\Studio\Exports\Video", "1.24 GB", "03:48"),
    ("Interview master.wav", r"D:\Studio\Audio\Raw", "486 MB", "48:12"),
    ("Website backup.zip", r"D:\Studio\Archive\2026", "172 MB", ""),
    ("Campaign reel.mp4", r"D:\Studio\Exports\Social", "96.3 MB", "00:45"),
    ("Lookbook.pdf", r"D:\Studio\Brand\Print", "64.1 MB", ""),
    ("Podcast ep12.mp3", r"D:\Studio\Audio\Podcast", "42.6 MB", "38:05"),
    ("Client pitch.pptx", r"D:\Studio\Decks\2026", "23.8 MB", ""),
    ("Contract (signed).pdf", r"D:\Studio\Legal\Clients", "8.42 MB", ""),
    ("Interview.mp3", r"D:\Studio\Audio\Raw", "5.02 MB", "04:18"),
    ("Cover photo.webp", r"D:\Studio\Brand\Photos", "4.17 MB", ""),
    ("Budget 2026.xlsx", r"D:\Studio\Finance\2026", "1.86 MB", ""),
    ("Brand guidelines.pdf", r"D:\Studio\Brand\Docs", "1.24 MB", ""),
    ("Campaign brief.docx", r"D:\Studio\Clients\Northwind", "1.12 MB", ""),
    ("Meeting notes.txt", r"D:\Studio\Notes\2026-12", "431 KB", ""),
    ("site.config.json", r"D:\Studio\Repository\config", "128 KB", ""),
    ("README.md", r"D:\Studio\Repository\docs", "42 KB", ""),
    ("Changelog.md", r"D:\Studio\Repository\docs", "18 KB", ""),
    ("brand-tokens.json", r"D:\Studio\Repository\config", "6 KB", ""),
    ("archive-index.csv", r"D:\Studio\Repository\data", "4 KB", ""),
    ("Everything.ini", r"D:\Everything", "119 KB", ""),
    ("Session.json", r"D:\Everything", "7 KB", ""),
    ("arke.exe", r"D:\tools\liu200501-GitHub\Arke\target\release", "12.4 MB", ""),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Col { Name, Path, Size, Len }

struct Proto {
    dark: bool,
    sort: Col,
    selected: Option<usize>,
    hover: Option<usize>,
    focus: FocusHandle,
}

impl Proto {
    fn palette(&self) -> Palette {
        if self.dark {
            Palette {
                row_even: hex(0x000000), row_odd: hex(0x202020),
                srt_even: hex(0x181818), srt_odd: hex(0x2f2f2f),
                head: hex(0x202020), head_sorted: hex(0x393939),
                slot: hex(0x303030), pad: hex(0x202020),
                divider: hex(0x474747), sorted_edge: hex(0x525252),
                head_top: hex(0x5f5f5f), head_hair: hex(0x303030),
                hover: hex(0x303030), selected: hex(0x727272),
                text: hex(0xf0f0f0), text_sub: hex(0xc8c8c8),
            }
        } else {
            Palette {
                row_even: hex(0xffffff), row_odd: hex(0xefefef),
                srt_even: hex(0xf7f7f7), srt_odd: hex(0xe7e7e7),
                head: hex(0xffffff), head_sorted: hex(0xffffff),
                slot: hex(0xefefef), pad: hex(0xf7f7f7),
                divider: hex(0xe7e7e7), sorted_edge: hex(0xe7e7e7),
                head_top: hex(0xdcdcdc), head_hair: hex(0xf7f7f7),
                hover: hex(0xdfdfdf), selected: hex(0xc8c8c8),
                text: hex(0x000000), text_sub: hex(0x202020),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    row_even: gpui::Rgba, row_odd: gpui::Rgba,
    srt_even: gpui::Rgba, srt_odd: gpui::Rgba,
    head: gpui::Rgba, head_sorted: gpui::Rgba,
    slot: gpui::Rgba, pad: gpui::Rgba,
    divider: gpui::Rgba, sorted_edge: gpui::Rgba,
    head_top: gpui::Rgba, head_hair: gpui::Rgba,
    hover: gpui::Rgba, selected: gpui::Rgba,
    text: gpui::Rgba, text_sub: gpui::Rgba,
}

const ROW_H: f32 = 27.2;
const W_NAME: f32 = 358.4;
const W_PATH: f32 = 521.6;
const W_SIZE: f32 = 103.2;
const W_LEN: f32 = 72.8;

impl Render for Proto {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let bg = if self.dark { hex(0x101012) } else { hex(0xf3f3f3) };
        let bar_bg = if self.dark { hex(0x18191b) } else { hex(0xfbfbfb) };
        let ink = if self.dark { hex(0xcdd0d5) } else { hex(0x1b1b1b) };
        let btn = if self.dark { hex(0x222326) } else { hex(0xe8e8e8) };

        let mut rows = div().flex().flex_col();
        for (i, item) in ITEMS.iter().enumerate() {
            let odd = i % 2 == 1;
            let base = if odd { p.row_odd } else { p.row_even };
            let srt = if odd { p.srt_odd } else { p.srt_even };
            let is_sel = self.selected == Some(i);
            let is_hov = self.hover == Some(i) && !is_sel;
            let fill = if is_sel {
                p.selected
            } else if is_hov {
                p.hover
            } else {
                base
            };
            let cell = |col: Col, w: f32, text: &str, align_end: bool| {
                let bg = if is_sel || is_hov {
                    fill
                } else if col == self.sort {
                    srt
                } else {
                    base
                };
                let color = if is_sel { hex(0xffffff) } else if col == Col::Path { p.text_sub } else { p.text };
                let mut d = div()
                    .w(px(w))
                    .flex_none()
                    .h(px(ROW_H))
                    .bg(bg)
                    .flex()
                    .items_center()
                    .px(px(10.))
                    .text_size(px(12.))
                    .text_color(color);
                if align_end {
                    d = d.justify_end();
                }
                d.child(SharedString::from((*text).to_owned()))
            };
            let mut row = div()
                .id(("row", i))
                .relative()
                .w_full()
                .h(px(ROW_H))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, _, _, cx| {
                    this.selected = Some(i);
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(move |this: &mut Self, _, _, cx| {
                    if this.hover != Some(i) {
                        this.hover = Some(i);
                        cx.notify();
                    }
                }))
                .child(div().w(px(1.)).h_full().bg(p.slot).flex_none())
                .child(div().w(px(8.)).h_full().bg(p.pad).flex_none())
                .child(div().w(px(1.)).h_full().bg(p.slot).flex_none())
                .child(cell(Col::Name, W_NAME, item.0, false))
                .child(cell(Col::Path, W_PATH, item.1, false))
                .child(cell(Col::Size, W_SIZE, item.2, true))
                .child(cell(Col::Len, W_LEN, item.3, true))
                .child(div().w(px(1.)).h_full().bg(p.slot).flex_none())
                .child(div().w(px(8.)).h_full().bg(p.pad).flex_none())
                .child(div().w(px(1.)).h_full().bg(p.slot).flex_none());
            if is_sel {
                row = row
                    .border_1()
                    .border_color(hex(0xffffff))
                    .border_dashed();
            }
            rows = rows.child(row);
        }

        let hcell = |col: Col, w: f32, label: &str, end: bool| {
            let on = self.sort == col;
            let mut d = div()
                .w(px(w))
                .flex_none()
                .h(px(36.8))
                .bg(if on { p.head_sorted } else { p.head })
                .flex()
                .items_center()
                .px(px(10.))
                .text_size(px(12.))
                .text_color(p.text)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this: &mut Self, _, _, cx| {
                    this.sort = col;
                    cx.notify();
                }));
            if end { d = d.justify_end(); }
            d.child(SharedString::from(if on { format!("{label} ▼") } else { label.to_owned() }))
        };

        div()
            .id("proto")
            .track_focus(&self.focus)
            .key_context("Proto")
            .on_action(cx.listener(|this: &mut Self, _: &ToggleTheme, _, cx| {
                this.dark = !this.dark; cx.notify();
            }))
            .size_full()
            .bg(bg)
            .flex()
            .flex_col()
            .child(
                div().h(px(43.)).flex_none().bg(bar_bg).flex().items_center().px(px(12.))
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).text_color(ink)
                        .child("Everything 交错行颜色 · GPUI 原生原型 v1"))
                    .child(div().px(px(10.)).py(px(3.)).bg(btn).rounded(px(4.)).cursor_pointer()
                        .text_size(px(12.)).text_color(ink)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this: &mut Self, _, _, cx| {
                            this.dark = !this.dark; cx.notify();
                        }))
                        .child(if self.dark { "深色" } else { "浅色" }))
                    .child(div().ml_auto().text_size(px(11.)).text_color(ink)
                        .child(format!("{} 个对象 · 点击选行 / 点列头换排序列", ITEMS.len())))
            )
            .child(
                div().flex_1().flex().items_start().justify_center().pt(px(24.))
                    .child(
                        div().flex().flex_col()
                            .child(div().h(px(1.)).bg(p.head_top))
                            .child(div().h(px(5.)).bg(p.head))
                            .child(div().h(px(1.)).bg(p.head_hair))
                            .child(
                                div().h(px(36.8)).flex()
                                    .child(div().w(px(1.)).bg(p.slot))
                                    .child(div().w(px(8.)).bg(p.pad))
                                    .child(div().w(px(1.)).bg(p.slot))
                                    .child(hcell(Col::Name, W_NAME, "名称", false))
                                    .child(hcell(Col::Path, W_PATH, "路径", false))
                                    .child(hcell(Col::Size, W_SIZE, "大小", true))
                                    .child(hcell(Col::Len, W_LEN, "长度", true))
                                    .child(div().w(px(1.)).bg(p.slot))
                                    .child(div().w(px(8.)).bg(p.pad))
                                    .child(div().w(px(1.)).bg(p.slot))
                            )
                            .child(div().h(px(1.)).bg(p.head_hair))
                            .child(rows)
                    )
            )
    }
}

fn main() {
    let app = application()
        .with_quit_mode(gpui::QuitMode::Explicit);
    app.run(move |cx: &mut App| {
        cx.bind_keys(vec![
            gpui::KeyBinding::new("escape", ToggleTheme, None),
        ]);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1160.), px(760.)),
                    cx,
                ))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(SharedString::from("Everything 交错行颜色 · GPUI 原生原型")),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Proto {
                dark: true,
                sort: Col::Size,
                selected: None,
                hover: None,
                focus: cx.focus_handle(),
            }),
        ).unwrap();
    });
}

