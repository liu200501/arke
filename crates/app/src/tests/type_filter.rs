// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! GPUI tests for the Details Type column's checkbox filter (`explorer/type_filter.rs`).

use super::*;
use crate::explorer::{TypeClass, TypeOption};
use gpui::Focusable as _;

/// The names the list shows now, sorted, so the test doesn't depend on the sort the header click
/// left behind.
fn shown(view: &Entity<Explorer>, cx: &mut VisualTestContext) -> Vec<String> {
    let mut names: Vec<String> = view
        .update(cx, |v, _| {
            v.view().map_or_default(|entries| {
                entries
                    .iter()
                    .map(|entry| entry.name.to_string())
                    .collect::<Vec<String>>()
            })
        });
    names.sort();
    names
}

fn row_of(options: &[TypeOption], class: TypeClass) -> usize {
    options
        .iter()
        .position(|option| option.classes.contains(&class))
        .unwrap_or_else(|| panic!("no option for {class:?}: {options:?}"))
}

/// Clicks the option for `class`, finding its row in the options as they are now (Windows' type
/// names may have arrived and changed the order).
fn click_option(view: &Entity<Explorer>, cx: &mut VisualTestContext, class: TypeClass) {
    let options = view.update(cx, |v, _| v.type_filter_options());
    let ix = row_of(&options, class);
    let row: &'static str = format!("type-filter-row-{ix}").leak();
    click_drawn(cx, row);
}

#[gpui::test]
fn type_header_checks_types_or_filters_and_keeps_them_when_reopened(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\t",
        vec![
            dir("docs"),
            file("a.txt", 1),
            file("b.txt", 2),
            file("c.jpg", 3),
            file("README", 4),
        ],
    );
    let (view, cx) = setup(cx, fs, Arc::default(), r"C:\t");
    wait_until(cx, &view, "load", loaded(r"C:\t"));
    let all = shown(&view, cx);
    assert_eq!(all.len(), 5);

    click_drawn(cx, "details-header-type");
    assert!(view.update(cx, |v, _| v.type_filter_open_for_test()));
    let txt = TypeClass::Extension("txt".into());
    let jpg = TypeClass::Extension("jpg".into());
    let folder = TypeClass::Folder;
    click_option(&view, cx, txt.clone());
    assert_eq!(shown(&view, cx), ["a.txt", "b.txt"]);
    assert!(view.update(cx, |v, _| v.type_filter_open_for_test()));

    click_option(&view, cx, jpg.clone());
    assert_eq!(shown(&view, cx), ["a.txt", "b.txt", "c.jpg"], "checked types are ORed");

    click_option(&view, cx, folder.clone());
    assert_eq!(
        shown(&view, cx),
        ["a.txt", "b.txt", "c.jpg", "docs"],
        "the folder option is ORed too"
    );

    // Clicking the header again closes the popup; reopening keeps what was checked.
    click_drawn(cx, "details-header-type");
    assert!(!view.update(cx, |v, _| v.type_filter_open_for_test()));
    click_drawn(cx, "details-header-type");
    assert!(view.update(cx, |v, _| v.type_filter_open_for_test()));
    assert_eq!(view.update(cx, |v, _| v.type_filter_checked_for_test()).len(), 3);

    // Unchecking every box shows the whole folder again.
    click_option(&view, cx, txt);
    click_option(&view, cx, jpg);
    click_option(&view, cx, folder);
    assert_eq!(shown(&view, cx), all);
}

#[gpui::test]
fn type_filter_ands_with_the_query_and_escape_closes(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\t",
        vec![file("alpha.txt", 1), file("beta.txt", 2), file("alpha.jpg", 3)],
    );
    let (view, cx) = setup(cx, fs, Arc::default(), r"C:\t");
    wait_until(cx, &view, "load", loaded(r"C:\t"));
    click_drawn(cx, "details-header-type");
    click_option(&view, cx, TypeClass::Extension("txt".into()));
    assert_eq!(shown(&view, cx), ["alpha.txt", "beta.txt"]);

    // Escape closes the popup, keeping the checks and the filtered list.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.update(cx, |v, _| v.type_filter_open_for_test()));
    assert_eq!(shown(&view, cx), ["alpha.txt", "beta.txt"]);

    // The search box's query is ANDed with the checked type: alpha leaves only alpha.txt.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.write_query_for_test("alpha", window, cx));
    });
    cx.run_until_parked();
    assert_eq!(shown(&view, cx), ["alpha.txt"]);

    // Reopened, Escape closes it again; the checks and the query stay.
    cx.update(|window, cx| {
        window.focus(&view.read(cx).focus_handle(cx), cx);
    });
    cx.run_until_parked();
    click_drawn(cx, "details-header-type");
    cx.run_until_parked();
    assert!(view.update(cx, |v, _| v.type_filter_open_for_test()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.update(cx, |v, _| v.type_filter_open_for_test()));
    assert_eq!(shown(&view, cx), ["alpha.txt"]);

    // Clear filters clears the Type boxes; the name text stays, as filters.rs documents.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.clear_filters(window, cx));
    });
    cx.run_until_parked();
    assert_eq!(shown(&view, cx), ["alpha.jpg", "alpha.txt"]);
    assert!(view.update(cx, |v, _| v.type_filter_checked_for_test().is_empty()));
}
