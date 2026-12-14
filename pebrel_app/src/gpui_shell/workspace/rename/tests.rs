use super::*;
use crate::gpui_shell::terminal::view::TerminalLaunch;
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        let _ = window.draw(cx);
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| {
        window.refresh();
        let _ = window.draw(cx);
    });
    cx.run_until_parked();
}

struct RenameFixture {
    workspace: Entity<NebulaWorkspace>,
    ids: [u64; 2],
    headers: [&'static str; 2],
    _directory: tempfile::TempDir,
}

impl RenameFixture {
    fn open(cx: &mut TestAppContext) -> (Self, VisualTestContext) {
        let directory = tempfile::tempdir().unwrap();
        // An absolute missing program avoids PATH lookup and never starts a user shell.
        let program = directory.path().join("pebrel-test-missing-shell");
        let hub = crate::runtime_api::RuntimeHub::new();
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::init(cx);
            windowing::initialize(cx, hub.clone());
        });
        let mut result = None;
        let (_, window) = cx.add_window_view(|window, cx| {
            let workspace = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    hub,
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            let ids = workspace.update(cx, |workspace, cx| {
                workspace.tabs_position = pebrel_settings::TabsPositionName::Sidebar;
                let panes = (0..2)
                    .map(|_| {
                        workspace.new_pane(
                            (80, 24),
                            TerminalLaunch::Local {
                                cwd: Some(directory.path().to_path_buf()),
                                shell: Some(pebrel_terminal::tty::Shell::new(
                                    program.to_string_lossy().into_owned(),
                                    vec![],
                                )),
                                shell_name: None,
                            },
                            None,
                            window,
                            cx,
                        )
                    })
                    .collect::<Vec<_>>();
                let ids = [panes[0].id, panes[1].id];
                let mut tree = SplitTree::leaf(ids[0]);
                assert!(tree.split_leaf(ids[0], ids[1], SplitDirection::LeftRight, 0.5));
                workspace.insert_tab_at(
                    0,
                    WorkspaceTab::Terminal {
                        panes,
                        tree,
                        focused: ids[0],
                        zoomed: false,
                        broadcast: false,
                    },
                    TabMeta { custom_name: Some("group-title".into()), ..Default::default() },
                );
                workspace.focus_active(window, cx);
                cx.notify();
                ids
            });
            result = Some((workspace.clone(), ids));
            Root::new(workspace, window, cx)
        });
        let (workspace, ids) = result.unwrap();
        // GPUI's test selector API requires static strings; allocate once per pane.
        let headers = ids.map(|id| &*Box::leak(format!("pane-header-grip-{id}").into_boxed_str()));
        let mut window = window.clone();
        window.update(|window, _| window.activate_window());
        settle(&mut window);
        // Startup settings are asynchronous; choose the test layout afterwards.
        workspace.update(&mut window, |workspace, cx| {
            workspace.tabs_position = pebrel_settings::TabsPositionName::Sidebar;
            workspace.sync_settings_layout(true);
            cx.notify();
        });
        settle(&mut window);
        (Self { workspace, ids, headers, _directory: directory }, window)
    }

    fn open_menu(&self, index: usize, cx: &mut VisualTestContext) {
        let position = self.workspace.read_with(cx, |workspace, _| {
            let pane = *workspace.pane_bounds.borrow().get(&self.ids[index]).unwrap();
            gpui::point(pane.center().x, pane.top() + px(14.0))
        });
        cx.simulate_mouse_move(position, None, Modifiers::default());
        settle(cx);
        cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::default());
        settle(cx);
        self.workspace.read_with(cx, |workspace, _| {
            assert_eq!(
                workspace.tab_menu.as_ref().and_then(|menu| menu.pane),
                Some(self.ids[index]),
                "right click must open the addressed pane menu"
            );
        });
        // The menu stays open after leaving the pane's hover area.
        cx.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, Modifiers::default());
        settle(cx);
        cx.update(|window, _| {
            assert!(
                window.context_stack().iter().any(|context| context.contains("PopupMenu")),
                "deferred terminal focus must not steal focus from the menu"
            );
        });
    }

    /// Sidebar grips stay hidden until the top edge of their pane is hovered.
    fn grip(&self, index: usize, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
        let position = self.workspace.read_with(cx, |workspace, _| {
            let bounds = *workspace.pane_bounds.borrow().get(&self.ids[index]).unwrap();
            gpui::point(bounds.center().x, bounds.top() + px(14.0))
        });
        cx.simulate_mouse_move(position, None, Modifiers::default());
        settle(cx);
        cx.debug_bounds(self.headers[index]).expect("pane title is visible").center()
    }

    fn edit(&self, index: usize, cx: &mut VisualTestContext) {
        let position = self.grip(index, cx);
        cx.simulate_click(position, Modifiers::default());
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: 2,
        });
        settle(cx);
        assert_eq!(
            self.workspace.read_with(cx, |w, _| w.pane_rename.as_ref().unwrap().pane_id),
            self.ids[index],
        );
    }

    fn save(&self, index: usize, value: &str, cx: &mut VisualTestContext) {
        self.edit(index, cx);
        cx.simulate_input(value);
        save_outside(cx);
        assert_eq!(self.name(index, cx).as_deref(), Some(value));
    }

    fn name(&self, index: usize, cx: &VisualTestContext) -> Option<String> {
        self.workspace.read_with(cx, |w, _| {
            let WorkspaceTab::Terminal { panes, .. } = &w.tabs[0] else { panic!() };
            panes.iter().find(|pane| pane.id == self.ids[index]).unwrap().custom_name.clone()
        })
    }

    fn value(&self, cx: &VisualTestContext) -> String {
        self.workspace.read_with(cx, |w, cx| {
            w.pane_rename.as_ref().unwrap().input.read(cx).value().to_string()
        })
    }
}

fn save_outside(cx: &mut VisualTestContext) {
    cx.simulate_click(gpui::point(px(2.0), px(200.0)), Modifiers::default());
    settle(cx);
}

fn undo(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(match crate::platform::Platform::current() {
        crate::platform::Platform::MacOS => "cmd-z",
        _ => "ctrl-z",
    });
}

fn redo(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(match crate::platform::Platform::current() {
        crate::platform::Platform::MacOS => "cmd-shift-z",
        _ => "ctrl-y",
    });
}

#[gpui::test]
fn title_editor_keeps_the_configured_font_inside_its_line_box(cx: &mut TestAppContext) {
    let (fixture, mut cx) = RenameFixture::open(cx);
    for font_size in [15.0, 24.0] {
        cx.update(|_, cx| {
            let mut settings = crate::gpui_shell::config::Settings::load_with_runtime(
                pebrel_settings::ThemeName::Nord,
                pebrel_settings::RuntimeSettings::from_raw(&pebrel_settings::RawSettings::default()),
            );
            settings.ui_font_size_px = font_size;
            cx.set_global(settings);
            gpui_component::Theme::global_mut(cx).font_family = "Segoe UI".into();
        });
        fixture.edit(0, &mut cx);
        cx.simulate_input("gjpqy");
        settle(&mut cx);
        let glyph_height = cx.update(|window, _| {
            let glyphs = window.text_system().shape_line(
                "gjpqy".into(),
                px(font_size),
                &[gpui::TextStyle { font_family: "Segoe UI".into(), ..Default::default() }
                    .to_run(5)],
                None,
            );
            glyphs.ascent + glyphs.descent
        });
        fixture.workspace.read_with(&cx, |workspace, cx| {
            let input = workspace.pane_rename.as_ref().unwrap().input.read(cx);
            let line_height = input.line_height().expect("the real input has been painted");
            assert!(
                line_height >= glyph_height,
                "{font_size}px text is clipped by a {line_height:?} line box"
            );
            assert_eq!(input.value(), "gjpqy");
        });
        cx.simulate_keystrokes("enter");
        settle(&mut cx);
        assert_eq!(fixture.name(0, &cx).as_deref(), Some("gjpqy"));
    }
}

#[gpui::test]
fn automatic_task_titles_follow_clicked_panes_and_preserve_manual_tab_names(
    cx: &mut TestAppContext,
) {
    use pebrel_terminal::event::Event;

    let (fixture, mut cx) = RenameFixture::open(cx);
    fixture.workspace.update(&mut cx, |workspace, cx| {
        let WorkspaceTab::Terminal { panes, .. } = &workspace.tabs[0] else { panic!() };
        for (pane, task) in panes.iter().zip(["修复前端登录", "验证后端接口"]) {
            pane.view.update(cx, |view, cx| {
                let _receiver = view.install_completion_test_session();
                for event in
                    [Event::Title("NEBULA|/srv/project||codex".into()), Event::Title(task.into())]
                {
                    view.remote_files_test_event(event, cx);
                }
            });
        }
        assert_eq!(workspace.tab_title(0, cx), "group-title");
        apply_commit_rename(&mut workspace.tab_meta[0], "");
        assert_eq!(workspace.tab_title(0, cx), "修复前端登录");
        assert_eq!(workspace.tab_presentation(0, cx, true).title, "修复前端登录");
        cx.notify();
    });
    settle(&mut cx);
    let target = fixture.grip(1, &mut cx);
    cx.simulate_click(target, Modifiers::default());
    settle(&mut cx);
    fixture.workspace.update(&mut cx, |workspace, cx| {
        assert_eq!(workspace.tab_title(0, cx), "验证后端接口");
        assert_eq!(workspace.tab_presentation(0, cx, false).title, "验证后端接口");
        apply_commit_rename(&mut workspace.tab_meta[0], "我的工作区");
        assert_eq!(workspace.tab_title(0, cx), "我的工作区");
        assert_eq!(workspace.tab_presentation(0, cx, true).title, "我的工作区");
    });
}

#[gpui::test]
fn saved_names_undo_redo_then_typing_uses_native_history(cx: &mut TestAppContext) {
    let (fixture, mut cx) = RenameFixture::open(cx);
    for name in ["第一次命名", "第二次命名", "第三次命名"] {
        fixture.save(0, name, &mut cx);
    }
    fixture.edit(0, &mut cx);
    for name in ["第二次命名", "第一次命名", ""] {
        undo(&mut cx);
        assert_eq!(fixture.value(&cx), name);
    }
    undo(&mut cx);
    assert_eq!(fixture.value(&cx), "", "the oldest value is automatic mode");
    for name in ["第一次命名", "第二次命名", "第三次命名"] {
        redo(&mut cx);
        assert_eq!(fixture.value(&cx), name);
    }
    redo(&mut cx);
    assert_eq!(fixture.value(&cx), "第三次命名");
    cx.simulate_input("尚未保存");
    undo(&mut cx);
    assert_eq!(fixture.value(&cx), "第三次命名");
    undo(&mut cx);
    assert_eq!(fixture.value(&cx), "第三次命名", "text undo must not enter saved-name history");
    redo(&mut cx);
    assert_eq!(fixture.value(&cx), "尚未保存");
    cx.simulate_keystrokes("escape");
    settle(&mut cx);
    assert_eq!(fixture.name(0, &cx).as_deref(), Some("第三次命名"));
    fixture.edit(0, &mut cx);
    undo(&mut cx);
    assert_eq!(fixture.value(&cx), "第二次命名", "cancelled edits must not add a saved name");
    assert_eq!(fixture.name(1, &cx), None);
}

#[gpui::test]
fn saved_names_keep_only_32_previous_changes(cx: &mut TestAppContext) {
    let (fixture, mut cx) = RenameFixture::open(cx);
    for index in 0..35 {
        fixture.save(0, &format!("name-{index}"), &mut cx);
    }
    // Saving an unchanged value must not consume another history slot.
    fixture.edit(0, &mut cx);
    save_outside(&mut cx);
    fixture.edit(0, &mut cx);
    for index in (2..34).rev() {
        undo(&mut cx);
        assert_eq!(fixture.value(&cx), format!("name-{index}"));
    }
    undo(&mut cx);
    assert_eq!(fixture.value(&cx), "name-2", "older names have been evicted");
    for index in 3..35 {
        redo(&mut cx);
        assert_eq!(fixture.value(&cx), format!("name-{index}"));
    }
    redo(&mut cx);
    assert_eq!(fixture.value(&cx), "name-34");
    assert_eq!(fixture.name(1, &cx), None);
}

#[gpui::test]
fn custom_pane_names_survive_snapshot_json_and_workspace_restore(cx: &mut TestAppContext) {
    let (fixture, mut cx) = RenameFixture::open(cx);
    fixture.save(0, "前端", &mut cx);
    fixture.save(1, "后端", &mut cx);
    let snapshot = fixture.workspace.read_with(&cx, |w, cx| w.snapshot_session(cx));
    let json = serde_json::to_value(&snapshot).unwrap();
    // Check the actual payload, not just equality of two potentially empty snapshots.
    assert_eq!(json["tabs"][0]["layout"]["first"]["custom_name"], "前端");
    assert_eq!(json["tabs"][0]["layout"]["second"]["custom_name"], "后端");
    let restored: crate::session::Session = serde_json::from_value(json).unwrap();
    assert_eq!(snapshot, restored);
    cx.update(|window, cx| {
        fixture.workspace.update(cx, |w, cx| {
            assert!(w.restore_tab(&restored.tabs[0], false, window, cx));
        });
    });
    fixture.workspace.read_with(&cx, |w, cx| {
        let WorkspaceTab::Terminal { panes, tree, .. } = &w.tabs[1] else { panic!() };
        let names = tree
            .leaves()
            .iter()
            .map(|id| {
                let pane = panes.iter().find(|pane| pane.id == *id).unwrap();
                assert!(!fixture.ids.contains(id), "restored panes have new identities");
                assert!(pane.name_history.is_empty(), "undo history is not persisted");
                pane.custom_name.as_deref()
            })
            .collect::<Vec<_>>();
        assert_eq!(names, vec![Some("前端"), Some("后端")]);
        assert_eq!(w.meta(1).custom_name.as_deref(), Some("group-title"));
        let again = w.snapshot_session(cx);
        assert_eq!(again.tabs[1].layout, restored.tabs[0].layout);
    });
}

#[gpui::test]
fn sidebar_group_menu_projects_tabs_and_folds_without_closing_them(cx: &mut TestAppContext) {
    let (fixture, mut window) = RenameFixture::open(cx);
    let header = window.debug_bounds("sidebar-tabs-header").unwrap();
    let outside = gpui::point(header.right() + px(12.0), header.center().y);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    settle(&mut window);
    assert!(window.debug_bounds("sidebar-tab-grouping-icon").is_none());
    let open = |window: &mut VisualTestContext| {
        window.simulate_mouse_move(header.center(), None, Modifiers::default());
        settle(window);
        let trigger = window.debug_bounds("sidebar-tab-grouping").unwrap().center();
        window.simulate_mouse_move(trigger, None, Modifiers::default());
        settle(window);
        window.simulate_click(trigger, Modifiers::default());
        settle(window);
        window.simulate_mouse_move(outside, None, Modifiers::default());
        settle(window);
        window.update(|window, _| {
            assert!(window.context_stack().iter().any(|context| context.contains("PebrelTabMenu")));
        });
    };
    open(&mut window);
    window.simulate_keystrokes("escape");
    settle(&mut window);
    assert!(window.debug_bounds("sidebar-tab-group-0").is_none());
    open(&mut window);
    window.simulate_keystrokes("down down enter");
    settle(&mut window);
    let heading = window.debug_bounds("sidebar-tab-group-0").unwrap();
    let tab = window.debug_bounds("sidebar-tab-0").unwrap();
    assert!(heading.bottom() <= tab.top());
    let edge = gpui::point(heading.left() + px(6.0), heading.center().y);
    window.simulate_mouse_move(edge, None, Modifiers::default());
    settle(&mut window);
    window.simulate_click(edge, Modifiers::default());
    settle(&mut window);
    assert!(window.debug_bounds("sidebar-tab-0").is_none());
    fixture.workspace.read_with(&window, |w, _| {
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.active, 0);
        assert_eq!(w.tab_meta[0].custom_name.as_deref(), Some("group-title"));
    });
    window.simulate_click(edge, Modifiers::default());
    settle(&mut window);
    assert!(window.debug_bounds("sidebar-tab-0").is_some());
    open(&mut window);
    window.simulate_keystrokes("down enter");
    settle(&mut window);
    assert!(window.debug_bounds("sidebar-tab-group-0").is_none());
    assert!(window.debug_bounds("sidebar-tab-0").is_some());
}

#[gpui::test]
fn sidebar_header_icons_follow_hover_without_dismissing_the_group_menu(cx: &mut TestAppContext) {
    let (_fixture, mut window) = RenameFixture::open(cx);
    let header = window.debug_bounds("sidebar-tabs-header").unwrap();
    let outside = gpui::point(header.right() + px(12.0), header.center().y);
    let icons = ["sidebar-new-tab-icon", "sidebar-tab-grouping-icon"];

    window.simulate_mouse_move(outside, None, Modifiers::default());
    settle(&mut window);
    for icon in icons {
        assert!(window.debug_bounds(icon).is_none(), "{icon} visible at rest");
    }

    window.simulate_mouse_move(header.center(), None, Modifiers::default());
    settle(&mut window);
    for icon in icons {
        assert!(window.debug_bounds(icon).is_some(), "{icon} hidden over the header");
    }

    let grouping = window.debug_bounds("sidebar-tab-grouping").unwrap().center();
    window.simulate_mouse_move(grouping, None, Modifiers::default());
    settle(&mut window);
    window.simulate_click(grouping, Modifiers::default());
    settle(&mut window);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    settle(&mut window);
    for icon in icons {
        assert!(window.debug_bounds(icon).is_none(), "{icon} visible outside the header");
    }
    window.update(|window, _| {
        assert!(window.context_stack().iter().any(|context| context.contains("PebrelTabMenu")));
    });
}

#[gpui::test]
fn sidebar_panes_keep_their_full_surface_and_center_the_title(cx: &mut TestAppContext) {
    let (fixture, mut window) = RenameFixture::open(cx);
    window.simulate_resize(gpui::size(px(1100.0), px(720.0)));
    settle(&mut window);
    let body_selector = &*Box::leak(format!("pane-body-{}", fixture.ids[0]).into_boxed_str());
    let before = window.debug_bounds(body_selector).unwrap();
    fixture.workspace.read_with(&window, |workspace, _| {
        let pane = *workspace.pane_bounds.borrow().get(&fixture.ids[0]).unwrap();
        assert_eq!(before, pane, "sidebar chrome must not reserve a header row");
    });
    let hover = gpui::point(before.center().x, before.top() + px(14.0));
    window.simulate_mouse_move(hover, None, Modifiers::default());
    settle(&mut window);
    let grip = window.debug_bounds(fixture.headers[0]).unwrap();
    assert_eq!(grip.center().x, before.center().x);
    assert!(grip.size.width >= px(32.0));
    assert_eq!(window.debug_bounds(body_selector).unwrap(), before);
    window.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, Modifiers::default());
    settle(&mut window);
    assert_eq!(window.debug_bounds(body_selector).unwrap(), before);

    for width in [1100.0, 620.0] {
        window.simulate_resize(gpui::size(px(width), px(720.0)));
        for collapsed in [false, true] {
            fixture.workspace.update(&mut window, |workspace, cx| {
                workspace.sidebar_collapsed = collapsed;
                if let WorkspaceTab::Terminal { panes, .. } = &mut workspace.tabs[0] {
                    panes[0].custom_name =
                        Some("A very long window title with 中文 and a distant tail".repeat(4));
                }
                cx.notify();
            });
            settle(&mut window);
            let title = window.debug_bounds("active-pane-title").unwrap();
            let slot = window.debug_bounds("active-pane-title-slot").unwrap();
            let broadcast = window.debug_bounds("toolbar-broadcast").unwrap();
            let left_edge = if collapsed {
                window.debug_bounds("titlebar-left-tools").unwrap().right()
            } else {
                window.debug_bounds("workspace-sidebar").unwrap().right()
            };
            assert_eq!(slot.left(), left_edge, "align to the visible sidebar edge");
            assert_eq!(slot.right(), broadcast.left(), "stop before the first right tool");
            assert!((f32::from(title.center().x - slot.center().x)).abs() < 1.0);
            assert!(title.left() >= slot.left() + px(8.0));
            assert!(title.right() <= broadcast.left());
        }
    }
    // The retained top-tab layout still reserves the original 24px header.
    fixture.workspace.update(&mut window, |workspace, cx| {
        workspace.tabs_position = pebrel_settings::TabsPositionName::Top;
        cx.notify();
    });
    settle(&mut window);
    let body = window.debug_bounds(body_selector).unwrap();
    fixture.workspace.read_with(&window, |workspace, _| {
        let pane = *workspace.pane_bounds.borrow().get(&fixture.ids[0]).unwrap();
        assert_eq!(body.top() - pane.top(), px(super::super::pane_header::PANE_HEADER_H));
    });
    fixture.edit(0, &mut window);
    window.simulate_input("Top-mode name");
    window.simulate_keystrokes("enter");
    settle(&mut window);
    assert_eq!(fixture.name(0, &window).as_deref(), Some("Top-mode name"));
}

#[gpui::test]
fn sidebar_broadcast_and_grip_menu_target_the_current_pane(cx: &mut TestAppContext) {
    let (fixture, mut window) = RenameFixture::open(cx);
    let broadcast = window.debug_bounds("toolbar-broadcast").unwrap().center();
    window.simulate_click(broadcast, Modifiers::default());
    fixture.workspace.read_with(&window, |workspace, _| {
        let WorkspaceTab::Terminal { focused, broadcast, .. } = &workspace.tabs[0] else {
            panic!()
        };
        assert!(*broadcast);
        assert_eq!(*focused, fixture.ids[0]);
    });
    window.update(|window, cx| {
        let view = fixture.workspace.read(cx).tabs[0].focused_view().unwrap();
        assert!(view.read(cx).focus_handle(cx).is_focused(window));
    });
    // Open the second pane's real context menu, then use its keyboard navigation.
    fixture.open_menu(1, &mut window);
    window.simulate_keystrokes("down");
    settle(&mut window);
    window.simulate_keystrokes("enter");
    settle(&mut window);
    fixture.workspace.read_with(&window, |workspace, _| {
        assert_eq!(
            workspace.pane_rename.as_ref().expect("rename action opens the title editor").pane_id,
            fixture.ids[1]
        );
    });
    window.simulate_input("Second pane");
    window.simulate_keystrokes("enter");
    settle(&mut window);
    assert_eq!(fixture.name(1, &window).as_deref(), Some("Second pane"));
    assert_eq!(
        fixture
            .workspace
            .read_with(&window, |workspace, _| workspace.meta(0).custom_name.clone())
            .as_deref(),
        Some("group-title")
    );
    for expected_zoom in [true, false] {
        fixture.open_menu(1, &mut window);
        window.simulate_keystrokes("down down enter");
        settle(&mut window);
        fixture.workspace.read_with(&window, |workspace, _| {
            let WorkspaceTab::Terminal { zoomed, focused, .. } = &workspace.tabs[0] else {
                panic!()
            };
            assert_eq!(*zoomed, expected_zoom);
            assert_eq!(*focused, fixture.ids[1]);
            assert!(workspace.tab_menu.is_none());
        });
        window.update(|window, cx| {
            let view = fixture.workspace.read(cx).tabs[0].focused_view().unwrap();
            assert!(view.read(cx).focus_handle(cx).is_focused(window));
        });
    }
    fixture.open_menu(1, &mut window);
    window.simulate_keystrokes("escape");
    settle(&mut window);
    window.update(|window, cx| {
        let workspace = fixture.workspace.read(cx);
        assert!(workspace.tab_menu.is_none());
        assert!(
            workspace.tabs[0].focused_view().unwrap().read(cx).focus_handle(cx).is_focused(window)
        );
    });
    fixture.open_menu(1, &mut window);
    window.simulate_keystrokes("down down down enter");
    settle(&mut window);
    fixture.workspace.read_with(&window, |workspace, _| {
        let WorkspaceTab::Terminal { panes, focused, broadcast, .. } = &workspace.tabs[0] else {
            panic!()
        };
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].id, fixture.ids[0]);
        assert_eq!(*focused, fixture.ids[0]);
        assert!(!broadcast, "closing to one pane disables broadcast");
    });
    assert!(window.debug_bounds("toolbar-broadcast").is_none());
}
