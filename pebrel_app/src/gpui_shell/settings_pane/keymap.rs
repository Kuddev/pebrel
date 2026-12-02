//! 按键映射页：改键的捕获、冲突判定与键帽渲染。
//!
//! 键位模型本身在 `display::keymap`（两壳同读同写），这里只是它的编辑界面。
//! 从 `settings_pane.rs` 拆出来的理由不是"文件太长"，而是这一页与其余八页的
//! 耦合面只有两个方法：`section_keymap`（内容区取这一页）和
//! `handle_keymap_capture`（改键期间整页键盘事件改道给它）。其余十个——搜索
//! 口径、冲突集合、键帽拆分、行渲染——只服务这一页，摊在主文件里只是噪音。
//!
//! 其余项不提 `pub`：子模块看得见父模块的私有成员（`self.group`、
//! `self.runtime`、`design` 的行原语都照旧用），反向不行，所以只有上面那两
//! 个标了 `pub(super)`。

use super::*;
use crate::gpui_shell::workspace::quick_terminal::{self, Shortcut};

const WINDOW_TOGGLE_ROW: usize = crate::display::keymap::EDITABLE_ACTIONS.len() + 1;

fn global_action(row: usize) -> Option<Shortcut> {
    if row == WINDOW_TOGGLE_ROW {
        Some(Shortcut::WindowToggle)
    } else if row == crate::display::keymap::QUICK_TERMINAL_ROW {
        Some(Shortcut::QuickTerminal)
    } else {
        None
    }
}

/// A bare printable key (Enter/space/letters/digits/backspace without
/// modifiers) bound to a workspace-level action swallows normal typing. The
/// editor asks for confirmation before assigning one; the real fix for a
/// swallowed key lives in workspace/keyboard_bindings (Unbind). Tool keys
/// (F1-F24, arrows, home/end, pageup/pagedown, escape, tab) produce no text
/// input and need no guard.
pub(super) fn bare_printable_key_needs_guard(combo: &str) -> bool {
    let Some((mods, _)) = crate::display::keymap::parse_combo(combo) else { return false };
    if !mods.is_empty() {
        return false;
    }
    const GUARD_EXEMPT: &[&str] =
        &["escape", "tab", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"];
    let name = combo.trim().to_ascii_lowercase();
    // F1-F24 style function keys produce no text input; exempt them too.
    if name.starts_with('f') && name.len() > 1 && name[1..].parse::<u32>().is_ok() {
        return false;
    }
    !GUARD_EXEMPT.contains(&name.as_str())
}

impl SettingsPane {
    fn confirmation_shortcuts_label(cx: &App) -> &'static str {
        crate::gpui_shell::config::ui_language(cx)
            .text(crate::i18n::Message::CommonConfirmationDialogShortcuts)
    }

    fn confirmation_shortcuts_search_text(language: crate::display::UiLanguage) -> String {
        let message = crate::i18n::Message::CommonConfirmationDialogShortcuts;
        format!(
            "{} {} {} Enter / Esc",
            crate::i18n::UiLanguage::ZhCn.text(message),
            crate::i18n::UiLanguage::EnUs.text(message),
            language.text(message),
        )
        .to_lowercase()
    }

    fn keymap_query(&self, cx: &App) -> String {
        let query = self.settings_search_input.read(cx).value().trim().to_lowercase();
        // A section-name query opens the complete page; action/key queries filter rows.
        if search_header::matching_sections(&query, crate::gpui_shell::config::ui_language(cx))
            .contains(&7)
        {
            String::new()
        } else {
            query
        }
    }

    pub(super) fn keymap_matches_query(
        &self,
        query: &str,
        language: crate::display::UiLanguage,
    ) -> bool {
        use crate::display::keymap;
        let query = query.trim().to_lowercase();
        let matches = |text: String| query.split_whitespace().all(|word| text.contains(word));
        (0..keymap::editable_row_count() + 1)
            .filter(|flat| {
                crate::platform::CAPABILITIES.quick_terminal_hotkey
                    || *flat != keymap::QUICK_TERMINAL_ROW
            })
            .any(|flat| matches(self.keymap_row_haystack(flat, language)))
            || keymap::GPUI
                .readonly_rows()
                .iter()
                .enumerate()
                .any(|(index, _)| matches(Self::keymap_readonly_haystack(index, language)))
            || matches(Self::confirmation_shortcuts_search_text(language))
    }

    // ---- 按键映射编辑器（模型层 `display::keymap`，两壳同读同写）----

    /// Search the displayed action name, existing Chinese/English aliases and current keys.
    fn keymap_row_haystack(&self, flat: usize, language: crate::display::UiLanguage) -> String {
        use crate::display::keymap;
        let custom = keymap::build_bindings(&self.keymap_binds);
        let combo = if flat == WINDOW_TOGGLE_ROW {
            keymap::display_stored_combo(&self.runtime.window_toggle_hotkey)
        } else if flat == keymap::QUICK_TERMINAL_ROW {
            keymap::display_stored_combo(&self.runtime.quick_terminal_hotkey)
        } else {
            keymap::EDITABLE_ACTIONS
                .get(flat - 1)
                .and_then(|(action, ..)| keymap::GPUI.effective_combo(action, &custom))
                .map(|(combo, _)| combo)
                .unwrap_or_default()
        };
        let (zh, en, label) = if flat == WINDOW_TOGGLE_ROW {
            (
                "显示 隐藏 窗口",
                "show hide window Pebrel",
                language.text(crate::i18n::Message::SettingsKeymapWindowToggle),
            )
        } else if flat == keymap::QUICK_TERMINAL_ROW {
            (
                "快速终端",
                "Quick terminal",
                language.text(crate::i18n::Message::SettingsKeymapQuickTerminal),
            )
        } else {
            keymap::EDITABLE_ACTIONS
                .get(flat - 1)
                .map(|row| (row.1, row.2, keymap::action_label(row, language)))
                .unwrap_or(("", "", ""))
        };
        format!("{zh} {en} {label} {combo}").to_lowercase()
    }

    fn keymap_readonly_haystack(index: usize, language: crate::display::UiLanguage) -> String {
        use crate::display::keymap;
        let (zh, en, combo) = keymap::GPUI.readonly_rows()[index];
        let label = keymap::readonly_label(index, language);
        format!("{zh} {en} {label} {combo}").to_lowercase()
    }

    /// 过滤后的可见行（flat 下标，升序）。空查询 = 全部。
    fn keymap_visible(&self, cx: &App) -> Vec<usize> {
        use crate::display::keymap;
        let query = self.keymap_query(cx);
        let language = crate::gpui_shell::config::ui_language(cx);
        // 快速终端热键在没实现该功能的平台上不列出：改了也没有效果。
        let quick_terminal = crate::platform::CAPABILITIES.quick_terminal_hotkey;
        (0..keymap::editable_row_count() + 1)
            .filter(|flat| quick_terminal || *flat != keymap::QUICK_TERMINAL_ROW)
            .filter(|flat| {
                let haystack = self.keymap_row_haystack(*flat, language);
                query.split_whitespace().all(|word| haystack.contains(word))
            })
            .collect()
    }

    /// 冲突检测（旧壳 `keymap_clash_info` 同义）：同一 combo 多动作 → 逐行
    /// 标记 + 只报第一组的提示条。
    fn keymap_clashes(&self, language: crate::display::UiLanguage) -> (Vec<bool>, Option<String>) {
        use crate::display::keymap;
        let total = keymap::editable_row_count() + 1;
        let custom = keymap::build_bindings(&self.keymap_binds);
        let mut combos: Vec<Option<String>> = Vec::with_capacity(total);
        for flat in 0..total {
            let combo = if flat == WINDOW_TOGGLE_ROW {
                Some(keymap::display_stored_combo(&self.runtime.window_toggle_hotkey))
            } else if flat == keymap::QUICK_TERMINAL_ROW {
                Some(keymap::display_stored_combo(&self.runtime.quick_terminal_hotkey))
            } else {
                keymap::EDITABLE_ACTIONS
                    .get(flat - 1)
                    .and_then(|(action, ..)| keymap::GPUI.effective_combo(action, &custom))
                    .map(|(combo, _)| combo)
            };
            combos.push(combo.filter(|combo| !combo.is_empty()));
        }
        let name = |flat: usize| -> String {
            if flat == WINDOW_TOGGLE_ROW {
                language.text(crate::i18n::Message::SettingsKeymapWindowToggle).to_owned()
            } else if flat == keymap::QUICK_TERMINAL_ROW {
                language.text(crate::i18n::Message::SettingsKeymapQuickTerminal).to_owned()
            } else {
                keymap::EDITABLE_ACTIONS
                    .get(flat - 1)
                    .map(|row| keymap::action_label(row, language).to_owned())
                    .unwrap_or_default()
            }
        };
        let mut rows = vec![false; total];
        let mut note = None;
        for a in 0..total {
            let Some(combo_a) = combos[a].clone() else { continue };
            for b in (a + 1)..total {
                let Some(combo_b) = &combos[b] else { continue };
                if !combo_a.eq_ignore_ascii_case(combo_b) {
                    continue;
                }
                rows[a] = true;
                rows[b] = true;
                if note.is_none() {
                    let (a_name, b_name) = (name(a), name(b));
                    note = Some(language.tr_args(
                        "settings.keymap.conflict",
                        &[("combo", &combo_a), ("first", &a_name), ("second", &b_name)],
                    ));
                }
            }
        }
        (rows, note)
    }

    /// interceptor 与修饰键预览共用的录制状态机；按键是否应被独占由调用
    /// 方在进入这里前裁定，避免数据转换层意外吞掉普通设置输入。
    pub(super) fn handle_keymap_capture(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.keymap_capture else { return };
        match crate::display::keymap::capture_gpui(keystroke) {
            crate::display::keymap::CaptureOutcome::Cancel => {
                self.keymap_capture = None;
                self.keymap_capture_preview.clear();
                cx.notify();
            },
            crate::display::keymap::CaptureOutcome::ClearCustom => {
                self.keymap_clear_custom(row, cx);
            },
            crate::display::keymap::CaptureOutcome::Bind(combo) => {
                if !quick_terminal::captures(&combo, cx) {
                    self.keymap_assign(row, combo, window, cx, false);
                }
            },
            crate::display::keymap::CaptureOutcome::Pending => {},
        }
    }

    fn capture_global_shortcut(&self, row: usize, window: &Window, cx: &mut Context<Self>) {
        let pane = cx.entity().downgrade();
        let handle = window.window_handle();
        quick_terminal::capture(
            move |combo, cx| {
                handle
                    .update(cx, |_, window, cx| {
                        pane.update(cx, |pane, cx| {
                            if pane.keymap_capture != Some(row) {
                                return false;
                            }
                            if !window.is_window_active()
                                || !pane.focus_handle.contains_focused(window, cx)
                            {
                                pane.keymap_capture = None;
                                pane.keymap_capture_preview.clear();
                                cx.notify();
                                return false;
                            }
                            pane.keymap_assign(row, combo, window, cx, false);
                            true
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false)
            },
            cx,
        );
    }

    /// 捕获完成：一个动作只保留一条自定义绑定，但同一 combo 可以同时归属
    /// 多个动作。冲突不再靠静默注销旧动作来“解决”，而是由
    /// `keymap_clashes` 标记双方并显示警告条，让用户自己决定改哪一行。
    fn keymap_assign(
        &mut self,
        row: usize,
        combo: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        skip_bare_key_guard: bool,
    ) {
        use crate::display::keymap;
        self.keymap_capture = None;
        self.keymap_capture_preview.clear();
        // Guard: binding a bare printable key (Enter/space/letters/digits) to a
        // workspace-level action swallows normal typing from then on. Ask once;
        // confirming replays the assignment with the guard skipped.
        if !skip_bare_key_guard && bare_printable_key_needs_guard(&combo) {
            let language = crate::gpui_shell::config::ui_language(cx);
            let pane = cx.entity().downgrade();
            let description = language.format(
                crate::i18n::Message::SettingsKeymapBareDescription,
                &[("combo", combo.as_str())],
            );
            window.open_dialog(cx, move |dialog, window, _cx| {
                let pane = pane.clone();
                let combo = combo.clone();
                confirm_dialog(
                    dialog,
                    window,
                    language.text(crate::i18n::Message::SettingsKeymapBareTitle),
                    description.as_str(),
                    language.text(crate::i18n::Message::SettingsKeymapBareConfirm),
                    language.text(crate::i18n::Message::CommonCancel),
                    ButtonVariant::Danger,
                )
                .on_ok(move |_, window, cx| {
                    let _ = pane.update(cx, |this, cx| {
                        this.keymap_assign(row, combo.clone(), window, cx, true)
                    });
                    true
                })
            });
            cx.notify();
            return;
        }
        if let Some(action) = global_action(row) {
            self.change_global_shortcut(action, combo, cx);
            return;
        }
        let Some((action, ..)) = keymap::EDITABLE_ACTIONS.get(row - 1) else { return };
        keymap::GPUI.rebind_action(&mut self.keymap_binds, action, combo);
        self.persist_keybinds(cx);
    }

    /// Bare Backspace and the clear button both disable the binding.
    fn keymap_clear_custom(&mut self, row: usize, cx: &mut Context<Self>) {
        use crate::display::keymap;
        self.keymap_capture = None;
        self.keymap_capture_preview.clear();
        if let Some(action) = global_action(row) {
            self.change_global_shortcut(action, String::new(), cx);
            return;
        }
        let Some((action, ..)) = keymap::EDITABLE_ACTIONS.get(row - 1) else { return };
        keymap::GPUI.clear_action(&mut self.keymap_binds, action);
        self.persist_keybinds(cx);
    }

    fn keymap_reset_binding(&mut self, row: usize, cx: &mut Context<Self>) {
        use crate::display::keymap;
        self.keymap_capture = None;
        self.keymap_capture_preview.clear();
        if let Some(action) = global_action(row) {
            let combo = if action == Shortcut::QuickTerminal {
                keymap::DEFAULT_QUICK_TERMINAL_HOTKEY
            } else {
                ""
            };
            self.change_global_shortcut(action, combo.into(), cx);
            return;
        }
        let Some((action, ..)) = keymap::EDITABLE_ACTIONS.get(row - 1) else { return };
        keymap::GPUI.reset_action(&mut self.keymap_binds, action);
        self.persist_keybinds(cx);
    }

    fn change_global_shortcut(&mut self, action: Shortcut, combo: String, cx: &mut Context<Self>) {
        if self.keymap_shortcut_pending {
            return;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let custom = crate::display::keymap::build_bindings(&self.keymap_binds);
        let displayed = crate::display::keymap::display_stored_combo(&combo);
        let conflict = !displayed.is_empty()
            && crate::display::keymap::EDITABLE_ACTIONS.iter().any(|(action, ..)| {
                crate::display::keymap::GPUI
                    .effective_combo(action, &custom)
                    .is_some_and(|(bound, _)| bound.eq_ignore_ascii_case(&displayed))
            });
        if conflict {
            self.keymap_shortcut_feedback = Some((
                true,
                language.text(crate::i18n::Message::SettingsKeymapGlobalConflict).into(),
            ));
            cx.notify();
            return;
        }
        match quick_terminal::change(action, combo.clone(), cx) {
            Ok(receive) => {
                self.keymap_shortcut_pending = true;
                self.keymap_shortcut_feedback = Some((
                    false,
                    language.text(crate::i18n::Message::SettingsKeymapGlobalPending).into(),
                ));
                self.keymap_shortcut_task = Some(cx.spawn(async move |this, cx| {
                    let result =
                        receive.await.unwrap_or_else(|_| Err("Shortcut service stopped".into()));
                    let _ = this.update(cx, |this, cx| {
                        this.keymap_shortcut_pending = false;
                        this.keymap_shortcut_task = None;
                        let language = crate::gpui_shell::config::ui_language(cx);
                        this.keymap_shortcut_feedback = Some(match result {
                            Ok(()) => {
                                this.apply_persisted_runtime(&[(action.key(), combo.clone())], cx);
                                if let Some(trigger) = quick_terminal::desktop_trigger(action, cx) {
                                    (
                                        false,
                                        language.format(
                                            crate::i18n::Message::SettingsKeymapGlobalDesktopSaved,
                                            &[("combo", &trigger)],
                                        ),
                                    )
                                } else {
                                    (
                                        false,
                                        language
                                            .text(if combo.is_empty() {
                                                crate::i18n::Message::SettingsKeymapGlobalDisabled
                                            } else {
                                                crate::i18n::Message::SettingsKeymapGlobalSaved
                                            })
                                            .into(),
                                    )
                                }
                            },
                            Err(error) => (
                                true,
                                language.format(
                                    crate::i18n::Message::SettingsKeymapGlobalFailed,
                                    &[("error", &error)],
                                ),
                            ),
                        });
                        cx.notify();
                    });
                }));
            },
            Err(error) => {
                self.keymap_shortcut_feedback = Some((
                    true,
                    language.format(
                        crate::i18n::Message::SettingsKeymapGlobalFailed,
                        &[("error", &error)],
                    ),
                ))
            },
        }
        cx.notify();
    }

    /// keybind= 整表落盘 → 重载镜像 → 通知宿主热应用（工作区会重注入
    /// gpui 键位表）。persist 走通用路径拿重载与事件，这里补镜像。
    fn persist_keybinds(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = pebrel_settings::persist_keybinds(&self.keymap_binds) {
            crate::gpui_shell::try_write_stderr(format_args!(
                "[nebula:gpui] failed to persist keybinds: {err}"
            ));
        }
        self.keymap_binds = pebrel_settings::keybind_pairs();
        self.runtime = RuntimeSettings::load();
        cx.emit(SettingsPaneEvent::Changed);
        cx.notify();
    }

    /// 键帽 chip：捕获行回显预览；自定义 accent 描边；冲突 danger 底；
    /// 默认 ink_dim；未绑定 ink_faint（旧壳墨色分级裁定）。
    fn keymap_keycap(
        &self,
        text: &str,
        custom: bool,
        clash: bool,
        capturing: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let color = if clash {
            theme.danger
        } else if capturing {
            theme.link
        } else if custom {
            theme.link
        } else if text.is_empty() {
            crate::gpui_shell::theme::faint_ink(cx)
        } else {
            theme.muted_foreground
        };
        div()
            .min_w(px(72.0))
            .px_2()
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL * 0.75))
            .text_size(px(self.font_size_px(cx) * 0.86))
            .when(clash, |chip| chip.bg(theme.danger).text_color(theme.danger_foreground))
            .when(!clash && (custom || capturing), |chip| {
                chip.border_1().border_color(theme.link).text_color(color)
            })
            .when(!clash && !custom && !capturing, |chip| {
                chip.border_1().border_color(theme.border).text_color(color)
            })
            .child(if text.is_empty() && !capturing {
                SharedString::from(
                    crate::gpui_shell::config::ui_language(cx)
                        .text(crate::i18n::Message::SettingsKeymapUnbound),
                )
            } else {
                SharedString::from(text.to_owned())
            })
    }

    /// 一行「动作 + 键帽」。点击行进入捕获态（旧壳点行即捕获）。
    fn keymap_row(&self, flat: usize, clash: bool, cx: &Context<Self>) -> impl IntoElement {
        use crate::display::keymap;
        let language = crate::gpui_shell::config::ui_language(cx);
        let custom = keymap::build_bindings(&self.keymap_binds);
        let label: SharedString = if flat == WINDOW_TOGGLE_ROW {
            language.text(crate::i18n::Message::SettingsKeymapWindowToggle).into()
        } else if flat == keymap::QUICK_TERMINAL_ROW {
            language.text(crate::i18n::Message::SettingsKeymapQuickTerminal).into()
        } else {
            keymap::EDITABLE_ACTIONS
                .get(flat - 1)
                .map(|row| keymap::action_label(row, language).to_owned())
                .unwrap_or_default()
                .into()
        };
        let (text, is_custom) = if flat == WINDOW_TOGGLE_ROW {
            (
                keymap::display_stored_combo(&self.runtime.window_toggle_hotkey),
                !self.runtime.window_toggle_hotkey.is_empty(),
            )
        } else if flat == keymap::QUICK_TERMINAL_ROW {
            (
                keymap::display_stored_combo(&self.runtime.quick_terminal_hotkey),
                self.runtime.quick_terminal_hotkey != keymap::DEFAULT_QUICK_TERMINAL_HOTKEY,
            )
        } else {
            keymap::EDITABLE_ACTIONS
                .get(flat - 1)
                .and_then(|(action, ..)| keymap::GPUI.effective_combo(action, &custom))
                .map(|(combo, custom)| (combo, custom))
                .unwrap_or_else(|| (String::new(), false))
        };
        let capturing = self.keymap_capture == Some(flat);
        let cap_text = if capturing {
            if self.keymap_capture_preview.is_empty() {
                language.text(crate::i18n::Message::SettingsKeymapPressANewKey).to_owned()
            } else {
                format!("{}…", self.keymap_capture_preview)
            }
        } else {
            text.clone()
        };
        h_flex()
            .id(("keymap-row", flat))
            .debug_selector(move || format!("settings-keymap-row-{flat}"))
            .w_full()
            .h(px(SETTINGS_ROW_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .pr_4()
            .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
            .cursor_pointer()
            .hover(|style| style.bg(crate::gpui_shell::theme::settings_hover_bg(cx, false)))
            // mouse_down 而非 click：容器（section 根）同捕一个 mouse_down
            // 做「点击任何位置先撤销」，这里 stop_propagation 抢先处理
            // 「点别的行 = 捕获转移、点同一行 = 取消」（旧壳 input/chrome.rs
            // 的 SettingsHit::KeymapRow 分支同合同）。
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.keymap_shortcut_pending { return; }
                    if this.keymap_capture == Some(flat) {
                        this.keymap_capture = None;
                        this.keymap_capture_preview.clear();
                    } else {
                        this.keymap_capture = Some(flat);
                        this.keymap_capture_preview.clear();
                        // 焦点收到分区根：键盘事件沿根路径冒泡给捕获处理器，
                        // 搜索框不再分走按键。
                        window.focus(&this.focus_handle, cx);
                        this.capture_global_shortcut(flat, window, cx);
                    }
                    cx.notify();
                }),
            )
            .child(div().flex_1().min_w_0().pl_4().child(label))
            .child(self.keymap_keycap(&cap_text, is_custom, clash, capturing, cx))
            .child(h_flex().gap_1()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Button::new(("keymap-clear", flat)).ghost().small().icon(IconName::Close)
                    .cursor_pointer()
                    .tooltip(language.text(crate::i18n::Message::SettingsKeymapClear))
                    .on_click(cx.listener(move |this, _, _, cx| this.keymap_clear_custom(flat, cx))))
                .child(Button::new(("keymap-reset", flat)).ghost().small().icon(IconName::Redo2)
                    .cursor_pointer()
                    .tooltip(language.text(crate::i18n::Message::SettingsKeymapRestore))
                    .on_click(cx.listener(move |this, _, _, cx| this.keymap_reset_binding(flat, cx)))))
    }

    pub(super) fn section_keymap(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::display::keymap;

        let language = crate::gpui_shell::config::ui_language(cx);
        let visible = self.keymap_visible(cx);
        let (clash_rows, clash_note) = self.keymap_clashes(language);

        // 分组渲染（旧壳无框分组裁定）：组内可见行为空的组整组隐藏；组
        // 标题 0.86× 小字压在行块上方。
        let mut groups_block = v_flex().w_full().gap_1();
        if visible.contains(&WINDOW_TOGGLE_ROW) {
            groups_block = groups_block
                .child(self.keymap_row(WINDOW_TOGGLE_ROW, clash_rows[WINDOW_TOGGLE_ROW], cx))
                .child(
                    div()
                        .px_4()
                        .pb_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(language.text(crate::i18n::Message::SettingsKeymapWindowToggleHelp)),
                );
        }
        if let Some((failed, message)) = &self.keymap_shortcut_feedback {
            groups_block = groups_block.child(
                div()
                    .px_4()
                    .py_2()
                    .text_sm()
                    .text_color(if *failed {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(message.clone()),
            );
        }
        if crate::platform::CAPABILITIES.quick_terminal_hotkey {
            groups_block = groups_block.child(self.select_row(
                "quick_terminal_mode",
                language.text(crate::i18n::Message::SettingsQuickTerminalMode),
                language.text(crate::i18n::Message::SettingsQuickTerminalDescription),
                cx,
            ));
        }
        let mut start = 0usize;
        for (group, (.., count)) in keymap::GROUPS.iter().enumerate() {
            let end = start + count;
            let rows: Vec<_> = visible
                .iter()
                .filter(|flat| (start..end).contains(*flat))
                .map(|flat| self.keymap_row(*flat, clash_rows[*flat], cx))
                .collect();
            if !rows.is_empty() {
                groups_block = groups_block.child(
                    div()
                        .pt_3()
                        .pb_1()
                        .text_size(px(self.font_size_px(cx) * 0.86))
                        .text_color(cx.theme().muted_foreground)
                        .child(keymap::group_label(group, language)),
                );
                for row in rows {
                    groups_block = groups_block.child(row);
                }
            }
            start = end;
        }

        // 只读键位和确认对话框快捷键（不可编辑），随搜索过滤。
        let query = self.keymap_query(cx);
        let mut readonly: Vec<(&str, &str)> = keymap::GPUI
            .readonly_rows()
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                let haystack = Self::keymap_readonly_haystack(*index, language);
                query.split_whitespace().all(|word| haystack.contains(word))
            })
            .map(|(index, (.., combo))| (keymap::readonly_label(index, language), *combo))
            .collect();
        let dialog_label = Self::confirmation_shortcuts_label(cx);
        let dialog_shortcuts = Self::confirmation_shortcuts_search_text(language);
        if query.split_whitespace().all(|word| dialog_shortcuts.contains(word)) {
            readonly.push((dialog_label, "Enter / Esc"));
        }
        if !readonly.is_empty() {
            groups_block = groups_block.child(
                div()
                    .pt_3()
                    .pb_1()
                    .text_size(px(self.font_size_px(cx) * 0.86))
                    .text_color(cx.theme().muted_foreground)
                    .child(language.text(crate::i18n::Message::SettingsKeymapReadOnly)),
            );
            for (label, combo) in readonly {
                groups_block = groups_block.child(
                    h_flex()
                        .debug_selector(move || format!("settings-keymap-readonly-{label}"))
                        .w_full()
                        .h(px(SETTINGS_ROW_HEIGHT))
                        .flex_shrink_0()
                        .items_center()
                        .pr_4()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pl_4()
                                .text_color(crate::gpui_shell::theme::faint_ink(cx))
                                .child(label),
                        )
                        .child(
                            div()
                                .min_w(px(72.0))
                                .px_2()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL * 0.75))
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_size(px(self.font_size_px(cx) * 0.86))
                                .text_color(crate::gpui_shell::theme::faint_ink(cx))
                                .child(combo),
                        ),
                );
            }
        }

        v_flex()
            .w_full()
            // 捕获态的「点击任何位置先撤销」（旧壳 input/chrome.rs 的统一撤
            // 销合同）：行的 mouse_down 会 stop_propagation 自行处理转移/
            // 取消，其余
            // 任何落点冒泡到这里 = 纯取消。
            .when(self.keymap_capture.is_some(), |section| {
                section.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.keymap_capture.take().is_some() {
                            this.keymap_capture_preview.clear();
                            cx.notify();
                        }
                    }),
                )
            })
            // 冲突是允许存在的可见状态，用组件库的 Warning Alert 呈现；
            // 不再用自绘 danger 色块，也不静默删掉另一个动作。
            .when_some(clash_note, |section, note| {
                section.child(Alert::warning("keymap-clash-warning", note).small())
            })
            .child(groups_block)
            .child(
                div()
                    .pt_4()
                    .text_size(px(self.font_size_px(cx) * 0.86))
                    .text_color(cx.theme().muted_foreground)
                    .child(language.tr("settings.keymap.help")),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::bare_printable_key_needs_guard;

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn localized_copy_search_preserves_aliases_and_custom_keys(cx: &mut gpui::TestAppContext) {
        use super::*;
        use crate::display::{UiLanguage, keymap};

        cx.update(|cx| {
            gpui_component::init(cx);
            let mut settings = crate::gpui_shell::config::Settings::load(ThemeName::Nord);
            settings.ui_language = UiLanguage::JaJp;
            cx.set_global(settings);
        });
        let mut pane = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| SettingsPane::new(window, cx));
            pane = Some(view.clone());
            gpui_component::Root::new(view, window, cx)
        });
        let pane = pane.unwrap();
        let copy_row = keymap::EDITABLE_ACTIONS
            .iter()
            .position(|(action, ..)| *action == crate::config::Action::Copy)
            .unwrap()
            + 1;
        let copy_cwd_row = keymap::EDITABLE_ACTIONS
            .iter()
            .position(|(action, ..)| *action == crate::config::Action::CopyWorkingDirectory)
            .unwrap()
            + 1;
        cx.update(|window, cx| {
            pane.update(cx, |pane, cx| {
                pane.keymap_binds = vec![("ctrl+alt+y".into(), "Copy".into())];
                let matching_combo =
                    format!("コピー {}", keymap::display_stored_combo("ctrl+alt+y"));
                for query in ["コピー", "COPY", "复制"] {
                    pane.settings_search_input
                        .update(cx, |input, cx| input.set_value(query, window, cx));
                    assert_eq!(pane.keymap_visible(cx), vec![copy_row, copy_cwd_row], "{query}");
                    assert!(pane.matching_settings_sections(cx).contains(&7), "{query}");
                }
                pane.settings_search_input
                    .update(cx, |input, cx| input.set_value(&matching_combo, window, cx));
                assert_eq!(pane.keymap_visible(cx), vec![copy_row], "{matching_combo}");
                assert!(pane.matching_settings_sections(cx).contains(&7));
                let different_combo =
                    format!("コピー {}", keymap::display_stored_combo("ctrl+alt+z"));
                pane.settings_search_input
                    .update(cx, |input, cx| input.set_value(different_combo, window, cx));
                assert!(pane.keymap_visible(cx).is_empty());
                assert!(!pane.matching_settings_sections(cx).contains(&7));

                // The same pane uses the current language without a cached search index.
                cx.global_mut::<crate::gpui_shell::config::Settings>().ui_language =
                    UiLanguage::FrFr;
                pane.settings_search_input
                    .update(cx, |input, cx| input.set_value("Copier", window, cx));
                assert_eq!(pane.keymap_visible(cx), vec![copy_row, copy_cwd_row]);
                assert!(pane.matching_settings_sections(cx).contains(&7));
            });
        });
    }

    #[test]
    fn bare_printable_guard_catches_letters_enter_space_but_not_function_keys() {
        for combo in ["enter", "space", "a", "f", "1", "backspace", "delete"] {
            assert!(bare_printable_key_needs_guard(combo), "{combo} should need the guard");
        }
        for combo in [
            "f1", "f12", "escape", "tab", "up", "down", "left", "right", "home", "end", "pageup",
            "pagedown",
        ] {
            assert!(!bare_printable_key_needs_guard(combo), "{combo} must not raise the guard");
        }
        for combo in ["ctrl+enter", "alt+1", "win+space", "shift+f5"] {
            assert!(!bare_printable_key_needs_guard(combo), "{combo} has modifiers");
        }
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn global_window_row_captures_keys_and_reports_unavailable_registration(
    cx: &mut gpui::TestAppContext,
) {
    use crate::gpui_shell::settings_fixture::SettingsPaneHost;
    let filter = "gpui_shell::settings_pane::keymap::global_window_row_captures_keys_and_reports_unavailable_registration";
    if crate::platform::profile_test_isolation::run_exact_child(filter, None) {
        return;
    }
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        cx.set_global(crate::gpui_shell::config::Settings::load(ThemeName::Nord));
    });
    let before = std::fs::read(pebrel_settings::settings_path()).ok();
    let mut pane_out = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|cx| SettingsPane::new(window, cx));
        pane.update(cx, |pane, cx| {
            pane.keymap_binds.clear();
            pane.runtime.window_toggle_hotkey.clear();
            pane.settings_search_input
                .update(cx, |input, cx| input.replace_all("show hide", window, cx));
        });
        pane_out = Some(pane.clone());
        let host = cx.new(|_| SettingsPaneHost { pane });
        gpui_component::Root::new(host, window, cx)
    });
    let pane = pane_out.unwrap();
    cx.simulate_resize(gpui::size(px(900.0), px(700.0)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    assert_eq!(pane.read_with(cx, |pane, _| pane.active_section), 7);
    let selector: &'static str =
        Box::leak(format!("settings-keymap-row-{WINDOW_TOGGLE_ROW}").into_boxed_str());
    let bounds = cx.debug_bounds(selector).expect("global window shortcut row is visible");
    assert!(bounds.size.height >= px(32.0) && bounds.bottom() <= px(700.0));
    cx.simulate_click(bounds.center(), gpui::Modifiers::default());
    assert_eq!(pane.read_with(cx, |pane, _| pane.keymap_capture), Some(WINDOW_TOGGLE_ROW));
    cx.simulate_keystrokes("ctrl-alt-shift-f12");
    cx.run_until_parked();
    assert!(pane.read_with(cx, |pane, _| {
        pane.keymap_shortcut_feedback
            .as_ref()
            .is_some_and(|(error, text)| *error && !text.is_empty())
    }));
    assert!(!pane.read_with(cx, |pane, _| pane.keymap_shortcut_pending));
    assert_eq!(std::fs::read(pebrel_settings::settings_path()).ok(), before);
    assert!(pane.read_with(cx, |pane, _| pane.runtime.window_toggle_hotkey.is_empty()));
}
