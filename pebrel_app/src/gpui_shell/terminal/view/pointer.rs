use super::super::osc_links::link_modifier;
use super::*;
use gpui_component::WindowExt as _;

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;

/// Overlay 滚动条的拇指宽度、最小高度与命中放宽量（逻辑 px；旧壳
/// `scrollbar_geometry` 的 4/24/8 设备 px 在同一 DPI 语义下等值）。4px 的细条
/// 不好抓，所以命中带比可见拇指左右各宽 `SLOP`。
const SCROLLBAR_W: f32 = 4.0;
const SCROLLBAR_MIN_THUMB: f32 = 24.0;
const SCROLLBAR_SLOP: f32 = 8.0;

/// One lookup per continuous hover. Dropping the task cancels its UI handoff.
pub(super) struct LocalHover {
    raw: String,
    position: Point<Pixels>,
    prefix: Option<usize>,
    _task: gpui::Task<()>,
}

impl TerminalView {
    pub(in crate::gpui_shell::terminal) fn native_result_width(&self) -> Pixels {
        // 结果层不能遮住主滚动条及其真实命中余量。
        (self.cell_width * self.cols as f32 - px(SCROLLBAR_W + SCROLLBAR_SLOP)).max(px(0.0))
    }

    pub(in crate::gpui_shell::terminal) fn scrollbar_thumb(
        &self,
        display_offset: usize,
        history: usize,
    ) -> Option<Bounds<Pixels>> {
        let (display_offset, history) = self
            .native_results
            .projection
            .borrow()
            .scroll_state()
            .unwrap_or((display_offset, history));
        let visible = self.scrollbar_drag.is_some()
            || match self.scrollbar_visibility {
                pebrel_settings::ScrollbarVisibility::Auto => display_offset > 0,
                pebrel_settings::ScrollbarVisibility::Hover => self.scrollbar_hovered,
                pebrel_settings::ScrollbarVisibility::Always => true,
            };
        visible.then(|| self.scrollbar_geometry(display_offset, history)).flatten()
    }

    fn scrollbar_geometry(&self, display_offset: usize, history: usize) -> Option<Bounds<Pixels>> {
        let screen = self.rows;
        let total = history + screen;
        if screen == 0 || total <= screen {
            return None;
        }
        let track_top = self.origin.y.as_f32();
        let track_h = self.line_height.as_f32() * screen as f32;
        if track_h <= 1.0 {
            return None;
        }
        let min_thumb = SCROLLBAR_MIN_THUMB.min(track_h);
        let thumb_h = (track_h * screen as f32 / total as f32).clamp(min_thumb, track_h);
        // 视口顶端之上还剩多少行历史：0 = 拉到最顶，history = 贴着底部。
        let above = (history - display_offset) as f32;
        let max_y = (track_h - thumb_h).max(0.0);
        let thumb_y = track_top + (max_y * above / history as f32).clamp(0.0, max_y);
        // 浮在网格右缘（overlay 风格：不占列宽、不画轨道）。
        let grid_right = self.origin.x.as_f32() + self.cell_width.as_f32() * self.cols as f32;
        Some(Bounds::new(
            point(px(grid_right - SCROLLBAR_W), px(thumb_y)),
            gpui::size(px(SCROLLBAR_W), px(thumb_h)),
        ))
    }

    pub(in crate::gpui_shell::terminal) fn scrollbar_dragging(&self) -> bool {
        self.scrollbar_drag.is_some()
    }

    pub(in crate::gpui_shell::terminal) fn scrollbar_highlighted(&self) -> bool {
        self.scrollbar_dragging() || self.scrollbar_hovered
    }

    fn scrollbar_hot_zone(&self) -> Bounds<Pixels> {
        let right = self.origin.x + self.cell_width * self.cols as f32;
        Bounds::new(
            point(right - px(SCROLLBAR_W + SCROLLBAR_SLOP), self.origin.y),
            gpui::size(px(SCROLLBAR_W + 2.0 * SCROLLBAR_SLOP), self.line_height * self.rows as f32),
        )
    }

    fn update_scrollbar_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let hovered = self.scrollbar_hot_zone().contains(&position);
        if self.scrollbar_hovered != hovered {
            self.scrollbar_hovered = hovered;
            cx.notify();
        }
    }

    /// 回滚历史行数：拇指高度与拖拽反算的分母来源。
    pub(in crate::gpui_shell::terminal) fn history_size(&self) -> usize {
        if let Some((_, history)) = self.native_results.projection.borrow().scroll_state() {
            return history;
        }
        self.session.as_ref().map(|s| s.term.lock().history_size()).unwrap_or(0)
    }

    /// 命中滚动条则返回「指针在拇指内的 y 偏移」；落在轨道上（拇指上下方）
    /// 返回半个拇指高＝拇指跳到指针处居中（旧壳 `scrollbar_grab` 同合同）。
    pub(super) fn scrollbar_grab(
        &self,
        position: Point<Pixels>,
        display_offset: usize,
        history: usize,
    ) -> Option<f32> {
        let thumb = self.scrollbar_thumb(display_offset, history)?;
        if !self.scrollbar_hot_zone().contains(&position) {
            return None;
        }
        let y = position.y.as_f32();
        let thumb_top = thumb.origin.y.as_f32();
        let thumb_h = thumb.size.height.as_f32();
        if y >= thumb_top && y <= thumb_top + thumb_h {
            Some(y - thumb_top)
        } else {
            Some(thumb_h / 2.0)
        }
    }

    /// 把拖动中的指针 y 反算回 `display_offset`——`scrollbar_thumb` 那套定位
    /// 数学的逆运算（旧壳 `scrollbar_target_offset` 同合同）。
    pub(super) fn scrollbar_target_offset(&self, y: f32, grab: f32, history: usize) -> usize {
        let Some(thumb) = self.scrollbar_geometry(0, history) else { return 0 };
        let track_top = self.origin.y.as_f32();
        let travel = self.line_height.as_f32() * self.rows as f32 - thumb.size.height.as_f32();
        if travel <= 0.0 {
            return 0;
        }
        let above = ((y - grab - track_top) / travel * history as f32)
            .round()
            .clamp(0.0, history as f32) as usize;
        history - above
    }

    /// 一次取锁读出滚动条几何要的两个量：当前回滚位置与历史行数。
    pub(super) fn scroll_state(&self) -> (usize, usize) {
        if let Some(state) = self.native_results.projection.borrow().scroll_state() {
            return state;
        }
        self.session
            .as_ref()
            .map(|s| {
                let term = s.term.lock();
                (term.grid().display_offset(), term.history_size())
            })
            .unwrap_or((0, 0))
    }

    /// 把回滚位置落到 `target`（滚动条拖拽的落点提交）。
    pub(super) fn scroll_to_offset(&self, target: usize, current: usize) {
        if let Some(session) = &self.session
            && self.native_results.scroll_to(target, &mut session.term.lock())
        {
            return;
        }
        if target == current {
            return;
        }
        if let Some(session) = &self.session {
            session.term.lock().scroll_display(Scroll::Delta(target as i32 - current as i32));
        }
    }

    fn visual_grid_point(&self, position: Point<Pixels>) -> (TermPoint, Side, Line) {
        let rel_x = (position.x - self.origin.x).as_f32() / self.cell_width.as_f32().max(1.0);
        let rel_y = (position.y - self.origin.y).as_f32() / self.line_height.as_f32().max(1.0);
        let col = (rel_x.floor().max(0.0) as usize).min(self.cols.saturating_sub(1));
        let projection = self.native_results.projection.borrow();
        let art_row = self.character_art.frame.mapped_source_row(rel_x, rel_y);
        let rel_y = art_row.unwrap_or_else(|| projection.source_row(rel_y));
        let row = (rel_y.floor().max(0.0) as usize)
            .min(projection.source_rows(self.rows).saturating_sub(1));
        let side = if rel_x.fract() > 0.5 { Side::Right } else { Side::Left };
        let Some(session) = self.session.as_ref() else {
            return (TermPoint::new(Line(row as i32), Column(col)), side, Line(0));
        };
        let term = session.term.lock();
        let viewport_origin = term.viewport_origin_for(self.rows);
        let point = if let Some(row) = art_row {
            // 压缩图案仍可显示源视口外的保留行，命中须返回真实源格。
            TermPoint::new(
                (viewport_origin + row.floor() as i32)
                    .max(term.topmost_line())
                    .min(term.bottommost_line()),
                Column(col),
            )
        } else {
            term.visual_viewport_to_point(self.rows, TermPoint::new(row, Column(col)))
        };
        (point, side, viewport_origin)
    }

    /// 像素坐标 → 网格坐标（含滚动偏移）与半格判定。
    pub(super) fn grid_point(&self, position: Point<Pixels>) -> (TermPoint, Side) {
        let (point, side, viewport_origin) = self.visual_grid_point(position);
        if self.reading.panel.is_some() {
            (point, side)
        } else {
            self.math.source_point(point, side, viewport_origin)
        }
    }

    /// 像素坐标 → 真实承载可见原文的源格。公式位图覆盖区与固定栏前的压缩
    /// 空白格不对应任何可见源字符格，返回 `None` 以免误命中已左移的链接。
    pub(super) fn link_grid_point(&self, position: Point<Pixels>) -> Option<TermPoint> {
        let (point, _, viewport_origin) = self.visual_grid_point(position);
        if self.reading.panel.is_some() {
            Some(point)
        } else {
            self.math.source_cell(point, viewport_origin)
        }
    }

    pub(super) fn selection_is_empty(&self) -> bool {
        self.session.as_ref().is_none_or(|session| {
            session.term.lock().selection.as_ref().is_none_or(|selection| selection.is_empty())
        })
    }

    pub(in crate::gpui_shell::terminal) fn toggle_output_fold(
        &mut self,
        id: u64,
        cx: &mut Context<Self>,
    ) {
        self.selecting = false;
        self.stop_selection_scroll();
        self.pending_link_open = false;
        self.link_hover = None;
        self.local_hover = None;
        self.native_results.toggle_fold(id);
        cx.notify();
    }

    pub(super) fn update_link_hover(
        &mut self,
        position: Point<Pixels>,
        mods: &gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let mut next = if self.selecting {
            None
        } else {
            self.session.as_ref().and_then(|session| {
                let point = self.link_grid_point(position)?;
                let term = session.term.lock();
                super::super::osc_links::highlighted_at(&term, &self.hint_config, point, mods)
                    .and_then(|hint| {
                        super::super::osc_links::hover_from_hint(
                            &term,
                            hint,
                            self.native_results.projection.borrow().source_rows(self.rows),
                            self.cols,
                            crate::gpui_shell::config::ui_language(cx),
                        )
                    })
            })
        };
        if let Some((raw, start)) = next.as_mut().and_then(|hover| hover.local_candidate.take()) {
            if self.local_hover.as_ref().is_none_or(|cached| cached.raw != raw) {
                let candidate = raw.clone();
                let modifiers = *mods;
                let lookup =
                    cx.background_spawn(
                        async move { crate::file_uri::local_hover_prefix(&candidate) },
                    );
                let task = cx.spawn(async move |this, cx| {
                    let prefix = lookup.await;
                    let _ = this.update(cx, |view, cx| {
                        let Some(cached) = view.local_hover.as_mut() else { return };
                        if cached.prefix == prefix {
                            return;
                        }
                        cached.prefix = prefix;
                        let position = cached.position;
                        view.update_link_hover(position, &modifiers, cx);
                    });
                });
                self.local_hover =
                    Some(LocalHover { raw, position, prefix: Some(start), _task: task });
            }
            if let Some(cached) = &mut self.local_hover {
                cached.position = position;
                if let Some(prefix) = cached.prefix {
                    let language = crate::gpui_shell::config::ui_language(cx);
                    let target = &cached.raw[..prefix];
                    if let Some(hover) = &mut next {
                        hover.preview =
                            super::super::osc_links::link_preview(target, self.cols, language);
                    }
                    next = next.filter(|hover| {
                        self.link_grid_point(position)
                            .is_some_and(|point| self.hover_contains(hover, point))
                    });
                }
            }
        } else {
            self.local_hover = None;
        }
        let changed = match (&self.link_hover, &next) {
            (None, None) => false,
            (Some(prev), Some(new)) => {
                prev.preview != new.preview
                    || prev.anchor_row != new.anchor_row
                    || prev.anchor_col != new.anchor_col
                    || prev.hint != new.hint
            },
            _ => true,
        };
        if changed {
            self.link_hover = next;
            cx.notify();
        }
    }

    fn hover_contains(&self, hover: &super::super::osc_links::LinkHover, point: TermPoint) -> bool {
        if !hover.hint.contains(point) {
            return false;
        }
        let Some(prefix) = self.local_hover.as_ref().and_then(|cached| cached.prefix) else {
            return true;
        };
        // Read through the cell instead of treating byte offsets as grid columns.
        self.session.as_ref().is_some_and(|session| {
            session.term.lock().bounds_to_string(*hover.hint.bounds().start(), point).len()
                <= prefix
        })
    }

    pub(super) fn clear_link_hover(&mut self, cx: &mut Context<Self>) {
        self.local_hover = None;
        if self.link_hover.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn try_open_hovered_link(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hover) = self.link_hover.as_ref() else { return };
        let Some(session) = self.session.as_ref() else { return };
        let (text, repaired_uri) = {
            let term = session.term.lock();
            (
                hover.hint.text(&*term).map(|t| t.into_owned()),
                hover.hint.repaired_hyperlink_uri(&*term),
            )
        };
        let Some(text) = text else { return };
        let cwd =
            super::super::osc_links::link_base_directory(&self.cwd, self.wsl_distro(), || {
                self.local_cwd()
            });
        super::super::osc_links::open_hint_match(
            &hover.hint,
            &text,
            repaired_uri.as_deref(),
            cwd.as_deref(),
            self.wsl_distro(),
            window,
            cx,
        );
    }

    /// 应用是否接管了鼠标（vim/htop 等）。Shift 按住时强制旁路——这是
    /// 终端的通用逃生门：应用吃鼠标时用户仍能选择/复制。
    pub(super) fn mouse_mode_active(&self, mods: &gpui::Modifiers) -> bool {
        !mods.shift && self.term_mode().intersects(TermMode::MOUSE_MODE)
    }

    /// Only unbuttoned motion reaches this path. The PTY can change tracking
    /// or switch screens while the view maps the pointer to a grid cell.
    fn send_hover_report(&mut self, point: TermPoint, generation: u64, mods: &gpui::Modifiers) {
        let Some(session) = self.session.as_ref() else { return };
        let term = session.term.lock();
        if self.exited.is_some()
            || term.mouse_input_generation() != generation
            || !term.mode().contains(TermMode::MOUSE_MOTION)
        {
            return;
        }
        let mods =
            mouse_protocol::ReportMods { shift: mods.shift, alt: mods.alt, control: mods.control };
        if let Some(bytes) =
            mouse_protocol::report(term.mode(), point, mouse_protocol::MOTION_ONLY, true, mods)
        {
            if !self.ssh_failed() {
                session.notifier.notify_mouse_motion(bytes, generation, false);
            }
            self.last_report_point = Some(point);
        }
    }

    /// 像素命中与绘制共用同一份候选几何，截短列表或上翻时也不会点错行。
    pub(super) fn completion_popup_geometry(
        &self,
    ) -> Option<super::super::element::CompletionPopupLayout> {
        if !suggest::popup_active(&self.suggest) {
            return None;
        }
        let (cursor_row, cursor_col) = self.suggest_anchor?;
        let cursor_row =
            self.native_results.projection.borrow().row(cursor_row as f32).max(0.0) as usize;
        completion_popup_layout(
            &self.suggest.completion_items,
            self.suggest.completion_selected,
            self.completion_viewport.offset,
            cursor_row,
            cursor_col,
            self.rows,
            self.cols,
            self.cell_width,
            self.line_height,
        )
    }

    pub(super) fn completion_popup_hit(&self, position: Point<Pixels>) -> Option<usize> {
        let popup = self.completion_popup_geometry()?;
        let content = popup.content_bounds(self.origin);
        if !content.contains(&position) {
            return None;
        }
        let row = ((position.y - content.origin.y).as_f32() / popup.row_height.as_f32()) as usize;
        let index = popup.offset + row;
        (index < self.suggest.completion_items.len()).then_some(index)
    }

    fn completion_popup_contains(&self, position: Point<Pixels>) -> bool {
        self.completion_popup_geometry()
            .is_some_and(|popup| popup.panel_bounds(self.origin).contains(&position))
    }

    fn completion_popup_scrollbar_grab(&self, position: Point<Pixels>) -> Option<f32> {
        let popup = self.completion_popup_geometry()?;
        let (track, thumb) =
            popup.scrollbar_bounds(self.origin, self.suggest.completion_items.len())?;
        let content = popup.content_bounds(self.origin);
        if position.x < content.right()
            || position.x >= content.right() + px(5.0)
            || position.y < track.origin.y
            || position.y >= track.bottom()
        {
            return None;
        }
        Some(if position.y >= thumb.origin.y && position.y < thumb.bottom() {
            (position.y - thumb.origin.y).as_f32()
        } else {
            thumb.size.height.as_f32() * 0.5
        })
    }

    fn scroll_completion_popup_to(&mut self, position: Point<Pixels>, released: bool) -> bool {
        if self.completion_viewport.scrollbar_grab.is_none() {
            return false;
        }
        let Some(popup) = self.completion_popup_geometry() else {
            self.completion_viewport.scrollbar_grab = None;
            return true;
        };
        let count = self.suggest.completion_items.len();
        let Some((track, thumb)) = popup.scrollbar_bounds(self.origin, count) else {
            self.completion_viewport.scrollbar_grab = None;
            return true;
        };
        self.completion_viewport.drag_scrollbar(
            (position.y - track.origin.y).as_f32(),
            (track.size.height - thumb.size.height).as_f32(),
            count,
            popup.rows,
            released,
        )
    }

    pub(in crate::gpui_shell::terminal) fn move_completion_popup_scrollbar(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let handled = if event.pressed_button == Some(MouseButton::Left) {
            self.scroll_completion_popup_to(event.position, false)
        } else {
            self.completion_viewport.scrollbar_grab.take().is_some()
        };
        if handled {
            cx.notify();
        }
        handled
    }

    pub(in crate::gpui_shell::terminal) fn finish_completion_popup_scrollbar(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let handled = self.scroll_completion_popup_to(position, true);
        if handled {
            cx.notify();
        }
        handled
    }

    /// 接受当前候选时只写入补全余量。即使余量为空也算已处理，Enter 不能
    /// 继续透传成一次命令执行。
    pub(super) fn accept_completion_popup(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = suggest::popup_take(&mut self.suggest) else { return false };
        self.accept_completion_item(item, cx)
    }

    pub(super) fn accept_completion_item(
        &mut self,
        item: crate::display::NebulaCompletionItem,
        cx: &mut Context<Self>,
    ) -> bool {
        let insert = item.insert;
        if !self.completion_editor.permits_insert(&insert) {
            return false;
        }
        self.completion_viewport.clear();
        let snapshot = self.completion_editor.snapshot(self.prompt_input_epoch).cloned();
        if item.replace_after_chars > 0 && snapshot.is_none() {
            return false;
        }
        let original =
            snapshot.as_ref().map(|snapshot| snapshot.line.clone()).unwrap_or_else(|| {
                if self.suggest.screen_line.is_empty() {
                    self.suggest.line_buf.clone()
                } else {
                    self.suggest.screen_line.clone()
                }
            });
        let cursor = snapshot.as_ref().map_or(original.len(), |snapshot| snapshot.cursor);
        let Some(head) = original.get(..cursor) else { return false };
        let Some(tail) = original.get(cursor..) else { return false };
        let tail: String = tail.chars().skip(item.replace_after_chars).collect();
        let mut before = head.to_owned();
        if item.replace_after_chars > 0 {
            // zsh need not bind Delete's CSI sequence. Traverse proven text,
            // then use the same native Backspace path as end-of-line edits.
            let right = super::super::keymap::encode(
                &gpui::Keystroke::parse("right").unwrap(),
                &self.term_mode(),
            )
            .unwrap_or_else(|| b"\x1b[C".to_vec());
            self.write_bytes(right.repeat(item.replace_after_chars));
        }
        if item.replace_chars + item.replace_after_chars > 0 {
            let backspace = super::super::keymap::encode(
                &gpui::Keystroke::parse("backspace").unwrap(),
                &self
                    .session
                    .as_ref()
                    .map(|session| *session.term.lock().mode())
                    .unwrap_or_default(),
            )
            .unwrap_or_else(|| vec![0x7f]);
            self.write_bytes(backspace.repeat(item.replace_chars + item.replace_after_chars));
            for _ in 0..item.replace_chars {
                before.pop();
                crate::display::nebula_input_backspace(&mut self.suggest);
            }
        }
        for c in insert.chars() {
            crate::display::nebula_input_char(&mut self.suggest, c);
        }
        let expected = format!("{before}{insert}{tail}");
        self.suggest.completion_suppressed_line = Some(expected.clone());
        if !insert.is_empty() {
            self.write_user_text(insert.clone(), false, insert.into_bytes(), cx);
        }
        self.suggest.expect_completion_echo(original, expected);
        self.completion_editor.invalidate();
        true
    }

    pub(super) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let touch = self.touch_press(event, cx);
        self.shell_pointer.invalidate();
        self.cancel_pointer_gesture();
        if touch && self.session.is_some() && !self.completion_popup_contains(event.position) {
            self.update_scrollbar_hover(event.position, cx);
            let grabs_bar = self.scrollbar_hovered && {
                let (offset, history) = self.scroll_state();
                self.scrollbar_grab(event.position, offset, history).is_some()
            };
            if !grabs_bar {
                self.defer_touch(event, window, cx);
                return;
            }
        }
        self.commit_left_down(event, window, cx);
    }

    pub(super) fn commit_left_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        cx.emit(TerminalViewEvent::FocusRequested);
        if self.session.is_none() {
            return;
        }
        if event.button == MouseButton::Left
            && let Some(grab) = self.completion_popup_scrollbar_grab(event.position)
        {
            self.completion_viewport.scrollbar_grab = Some(grab);
            self.scroll_completion_popup_to(event.position, false);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if event.button == MouseButton::Left
            && let Some(index) = self.completion_popup_hit(event.position)
        {
            self.suggest.completion_selected = Some(index);
            if self.accept_completion_popup(cx) {
                cx.notify();
                cx.stop_propagation();
                return;
            }
        }
        if self.completion_popup_contains(event.position) {
            cx.stop_propagation();
            return;
        }
        // 面板外第一次点击只负责关闭浮层，避免同一击又在终端里开选区或触发
        // TUI 鼠标协议；缓存当前行，行不变时浮层不会下一帧原地复活。
        if suggest::popup_dismiss(&mut self.suggest) {
            self.completion_viewport.clear();
            cx.notify();
            cx.stop_propagation();
            return;
        }
        // 滚动条是壳的控件，命中优先于选区和鼠标上报——否则在开了鼠标追踪的
        // TUI 里（codex/vim）根本抓不住条。隐藏时不占用正文的输入/选区。
        self.update_scrollbar_hover(event.position, cx);
        let (display_offset, history) = self.scroll_state();
        if let Some(grab) = self.scrollbar_grab(event.position, display_offset, history) {
            self.scrollbar_drag = Some(grab);
            let target = self.scrollbar_target_offset(event.position.y.as_f32(), grab, history);
            self.scroll_to_offset(target, display_offset);
            cx.notify();
            return;
        }
        if link_modifier(&event.modifiers) && event.click_count == 1 {
            self.update_link_hover(event.position, &event.modifiers, cx);
            if self.link_hover.is_some() {
                if let Some(session) = &self.session {
                    session.term.lock().selection = None;
                }
                self.selecting = false;
                self.pending_link_open = true;
                return;
            }
        }
        if self.mouse_mode_active(&event.modifiers) {
            self.begin_application_mouse(event, cx);
            return;
        }
        self.begin_shell_pointer(event);
        self.begin_selection(event, window, cx);
    }

    pub(super) fn begin_selection(
        &mut self,
        event: &MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (point, side) = self.grid_point(event.position);
        let ty = match event.click_count {
            1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        if let Some(session) = &self.session {
            let mut term = session.term.lock();
            // Shift+单击扩展既有选区到点击处（原生文本框行为，对齐旧壳）；
            // 其余情况都开新选区。
            let extend = event.modifiers.shift
                && event.click_count == 1
                && term.selection.as_ref().is_some_and(|s| !s.is_empty());
            match term.selection.as_mut() {
                Some(selection) if extend => selection.update(point, side),
                _ => term.selection = Some(Selection::new(ty, point, side)),
            }
        }
        self.selecting = true;
        // 自动回滚在这里就上弦，而不是等第一次「拖出网格」的移动事件：指针
        // 一旦离开元素 hitbox 就不再有 move 送进来，一甩到顶的拖法最后一个
        // 元素内事件往往还在网格中间，等 move 判定＝永远等不到（用户报的
        // 「甩到顶不动，往下再往上才滚」）。tick 自己看指针位置，网格内是
        // 一次比较就返回的空转。
        self.start_selection_scroll(window, cx);
        cx.notify();
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.move_application_mouse(event) {
            return;
        }
        self.update_output_hover(event, cx);
        self.update_scrollbar_hover(event.position, cx);
        // Retain the pressed link until release; dragging must not retarget it
        // or leak part of the consumed gesture to the application.
        if self.pending_link_open {
            return;
        }
        if self.move_completion_popup_scrollbar(event, cx) {
            cx.stop_propagation();
            return;
        }
        if event.pressed_button.is_none() {
            let index = self.completion_popup_hit(event.position);
            if self
                .completion_viewport
                .hover((event.position.x.as_f32(), event.position.y.as_f32()), index)
            {
                cx.notify();
            }
            if self.completion_popup_contains(event.position) {
                self.clear_link_hover(cx);
                cx.stop_propagation();
                return;
            }
        }
        // 拖条中：指针的整段轨迹都归滚动条，不进选区也不上报。
        if let Some(grab) = self.scrollbar_drag {
            if event.pressed_button != Some(MouseButton::Left) {
                self.scrollbar_drag = None;
                cx.notify();
                return;
            }
            let (display_offset, history) = self.scroll_state();
            let target = self.scrollbar_target_offset(event.position.y.as_f32(), grab, history);
            self.scroll_to_offset(target, display_offset);
            cx.notify();
            return;
        }
        if self.selecting {
            if event.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let (point, side) = self.grid_point(event.position);
            if let Some(session) = &self.session {
                if let Some(selection) = session.term.lock().selection.as_mut() {
                    selection.update(point, side);
                }
            }
            // 越界回滚不在这里判：链在按下时就起了（见 `start_selection_scroll`），
            // 指针是否出了网格由 tick 自己看——一甩到顶的拖法最后一个元素内
            // 事件往往还在网格中间，靠 move 判定就永远起不来。
            cx.notify();
            return;
        }
        // The element's hitbox already excludes occluding menus. Do not move
        // focus during a drag or let pointer movement dismiss modal input.
        if event.pressed_button.is_none()
            && !cx.has_active_drag()
            && window.is_window_active()
            && !self.focus_handle.is_focused(window)
            && cx.try_global::<Settings>().is_some_and(|settings| settings.focus_follows_mouse)
            && !window.has_active_dialog(cx)
            && !window.has_active_sheet(cx)
        {
            window.focus(&self.focus_handle, cx);
            cx.emit(TerminalViewEvent::FocusRequested);
        }
        if event.pressed_button.is_none() && link_modifier(&event.modifiers) {
            self.update_link_hover(event.position, &event.modifiers, cx);
            if self.link_hover.is_some() {
                return;
            }
        }
        if self.mouse_mode_active(&event.modifiers) {
            // A press from another pane, toolbar or a consumed popup click
            // cannot start an application's drag just by entering its hitbox.
            if event.pressed_button.is_some() {
                return;
            }
            self.clear_link_hover(cx);
            // Held buttons are handled by their gesture owner in capture phase.
            // Hover reports require all-motion tracking; unchanged cells are skipped.
            let Some(session) = self.session.as_ref() else { return };
            let generation = {
                let term = session.term.lock();
                if !term.mode().contains(TermMode::MOUSE_MOTION) {
                    return;
                }
                term.mouse_input_generation()
            };
            let (point, _) = self.grid_point(event.position);
            if self.last_report_point != Some(point) {
                self.send_hover_report(point, generation, &event.modifiers);
            }
            return;
        }
        self.update_link_hover(event.position, &event.modifiers, cx);
    }

    pub(super) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.touch.is_some() {
            self.finish_touch(event, window, cx);
            return;
        }
        self.finish_left_up(event, window, cx);
    }

    pub(super) fn finish_left_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.finish_application_mouse(Some(event)) {
            cx.stop_propagation();
            return;
        }
        if self.finish_completion_popup_scrollbar(event.position, cx) {
            cx.stop_propagation();
            return;
        }
        self.stop_selection_scroll();
        if self.scrollbar_drag.take().is_some() {
            self.update_scrollbar_hover(event.position, cx);
            cx.notify();
            return;
        }
        let pending_link_open = std::mem::take(&mut self.pending_link_open);
        if !pending_link_open && !self.selecting {
            return;
        }
        if self.selecting && !pending_link_open {
            self.finish_shell_pointer(event, cx);
        }
        self.selecting = false;
        let open_link = pending_link_open
            && self.selection_is_empty()
            && self
                .link_grid_point(event.position)
                .zip(self.link_hover.as_ref())
                .is_some_and(|(point, hover)| self.hover_contains(hover, point));
        if open_link {
            self.try_open_hovered_link(window, cx);
        } else if self.copy_on_select {
            self.copy_selection(false, window, cx);
        }
        cx.notify();
    }

    /// 指针在终端之外松手（拖到 tab 栏、别的 pane，或按下后甩出窗口——
    /// Windows 平台按下即 `SetCapture`，事件仍会送达）。GPUI 的 `on_mouse_up`
    /// 只在 hitbox 命中时派发，没有这条兜底，`selecting` 会一直停在按下态：
    /// 自动回滚停不下来，下一次移动还会继续改选区。
    pub(super) fn on_mouse_up_out(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cancel_touch() {
            cx.stop_propagation();
            return;
        }
        self.shell_pointer.invalidate();
        if self.finish_application_mouse(Some(event)) {
            cx.stop_propagation();
            return;
        }
        if self.finish_completion_popup_scrollbar(event.position, cx) {
            cx.stop_propagation();
            return;
        }
        self.stop_selection_scroll();
        let dragging_scrollbar = self.scrollbar_drag.take().is_some();
        self.scrollbar_hovered = false;
        self.pending_link_open = false;
        if !self.selecting {
            if dragging_scrollbar {
                cx.notify();
            }
            return;
        }
        self.selecting = false;
        // 指针不在终端上，链接打开不该发生；只补选中即复制这一条收尾。
        if self.copy_on_select {
            self.copy_selection(false, window, cx);
        }
        cx.notify();
    }

    /// 网格的上下边界（窗口坐标），自动回滚的触发线。旧壳用的是
    /// `padding_y` 与文本区底边，这里同义：卡内 8px 呼吸边距之内就已经
    /// 算「出了网格」。
    pub(super) fn grid_vertical_bounds(&self) -> (f32, f32) {
        let top = self.origin.y.as_f32();
        (top, top + self.line_height.as_f32() * self.rows as f32)
    }

    pub(super) fn selection_scroll_lines_at(&self, y: f32) -> i32 {
        let (top, bottom) = self.grid_vertical_bounds();
        selection_scroll_lines(y, top, bottom, self.rows as i32)
    }

    /// 选区拖拽全程常驻的自动回滚链：按下即起，松手才停。
    ///
    /// 不用「移动越界才起链」是因为那条判据依赖 move 事件送得到——指针离开
    /// 元素 hitbox 后 GPUI 就不再派发，一甩到顶的拖法最后一个元素内事件通常
    /// 还在网格中间，链于是永远起不来。常驻链把「是否越界」挪进 tick，指针
    /// 在网格内时它只是一次比较加返回，不重绘也不取 Term 锁。
    pub(super) fn start_selection_scroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.selection_scroll_active {
            return;
        }
        self.selection_scroll_active = true;
        self.selection_scroll_epoch = self.selection_scroll_epoch.wrapping_add(1);
        let epoch = self.selection_scroll_epoch;
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                executor.timer(SELECTION_SCROLL_INTERVAL).await;
                let keep = this.update_in(cx, |view, window, cx| {
                    view.selection_scroll_tick(epoch, window, cx)
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn stop_selection_scroll(&mut self) {
        if !self.selection_scroll_active {
            return;
        }
        self.selection_scroll_active = false;
        self.selection_scroll_epoch = self.selection_scroll_epoch.wrapping_add(1);
    }

    /// 一次自动回滚 tick：越界就滚 N 行，并把选区末端跟到指针**此刻**所在
    /// 的格；没越界就什么都不做，等下一次 tick。
    ///
    /// 位置每 tick 从 `window.mouse_position()` 现取而不是沿用最后一次 move：
    /// 指针停在元素外（tab 栏、下方的 pane）时根本不会再有 move 事件，沿用
    /// 旧值就等于速度被钉死在贴边那一档，旧壳「越拖越快」的手感会丢。
    ///
    /// 返回 `false` 表示这条定时器链该结束（松手、换会话，或被新链顶掉）。
    pub(super) fn selection_scroll_tick(
        &mut self,
        epoch: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if epoch != self.selection_scroll_epoch || !self.selection_scroll_active {
            return false;
        }
        if !self.selecting || self.session.is_none() {
            self.stop_selection_scroll();
            return false;
        }
        // 按下但还没拖出一个格：旧壳同样要求选区非空才滚，否则在卡片边距上
        // 按一下不动就会开始翻历史。
        if self.selection_is_empty() {
            return true;
        }
        let position = window.mouse_position();
        // A diagonal drag into the sidebar or a neighbouring split is not a
        // request to scroll beyond this terminal's top or bottom edge.
        if position.x < self.origin.x
            || position.x >= self.origin.x + self.cell_width * self.cols as f32
        {
            return true;
        }
        let lines = self.selection_scroll_lines_at(position.y.as_f32());
        if lines == 0 {
            return true;
        }
        if let Some(session) = &self.session {
            let (offset, history) = self.scroll_state();
            let target = (offset as i64 + i64::from(lines)).clamp(0, history as i64) as usize;
            self.scroll_to_offset(target, offset);
        }
        // 滚动换了视口到绝对行的映射，选区末端必须按滚动后的网格重算——
        // 否则视口滑过去了，选区还钉在原来那几行。两段各自取一次锁：
        // `grid_point` 内部还要读 Term，握着锁进去会自锁。
        let (point, side) = self.grid_point(position);
        if let Some(session) = &self.session
            && let Some(selection) = session.term.lock().selection.as_mut()
        {
            selection.update(point, side);
        }
        cx.notify();
        true
    }

    /// 选中复制只控制左键松手；右键始终按选区复制或粘贴，Ctrl 保留显式菜单入口。
    pub(super) fn on_right_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_touch();
        window.focus(&self.focus_handle, cx);
        cx.emit(TerminalViewEvent::FocusRequested);
        if suggest::popup_dismiss(&mut self.suggest) {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.session.is_none() {
            return;
        }
        if self.mouse_mode_active(&event.modifiers) && !event.modifiers.control {
            self.begin_application_mouse(event, cx);
            return;
        }
        let selected_text = self
            .session
            .as_ref()
            .and_then(|session| session.term.lock().selection_to_string())
            .filter(|text| !text.is_empty());
        if event.modifiers.control {
            cx.emit(TerminalViewEvent::SelectionContextMenuRequested {
                position: event.position,
                text: selected_text.unwrap_or_default(),
            });
        } else if selected_text.is_some() {
            self.copy_selection(true, window, cx);
        } else {
            self.paste(window, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn on_right_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.finish_application_mouse(Some(event)) {
            cx.stop_propagation();
        }
        cx.notify();
    }

    /// 中键只在鼠标模式下有意义（上报给应用）；旧壳在 Windows 上没有
    /// 中键粘贴路径，这里保持一致。
    pub(super) fn on_middle_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_touch();
        window.focus(&self.focus_handle, cx);
        cx.emit(TerminalViewEvent::FocusRequested);
        if suggest::popup_dismiss(&mut self.suggest) {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.mouse_mode_active(&event.modifiers) {
            self.begin_application_mouse(event, cx);
        }
        cx.notify();
    }

    pub(super) fn on_middle_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.finish_application_mouse(Some(event)) {
            cx.stop_propagation();
        }
        cx.notify();
    }

    pub(in crate::gpui_shell::terminal) fn on_scroll(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only physical events own the gesture. Runtime scroll requests go
        // straight to on_scroll_target and cannot suppress a user's next zoom.
        let ctrl = event.modifiers.control && !event.modifiers.alt;
        if self.wheel_zoom.suppress_tail(event.touch_phase, ctrl, std::time::Instant::now()) {
            cx.stop_propagation();
            return;
        }
        self.on_scroll_target(event, false, window, cx);
    }

    pub(super) fn on_scroll_target(
        &mut self,
        event: &ScrollWheelEvent,
        application_only: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if application_only && !self.term_mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        if let Some(session) = &self.session {
            session.term.lock().cancel_redraw_anchor();
        }
        let delta_y = event.delta.pixel_delta(self.line_height).y.as_f32();
        // 旧壳 `mouse_wheel_input`：Ctrl+滚轮先于一切滚动消费者，一步 1
        // 逻辑像素，钳在 4–64。设置页步进会写盘；这里同样写 `font_size=`，
        // 让下次启动跟上（旧壳只在其它设置落盘时顺便带走当前字号）。
        // 开关关闭时手势仍被整体消费：既不缩放，也不回落给下面的滚动逻辑。
        if event.modifiers.control && !event.modifiers.alt && delta_y != 0.0 {
            if crate::gpui_shell::config::ctrl_wheel_font_zoom(cx) {
                let step = if delta_y > 0.0 { 1.0 } else { -1.0 };
                self.zoom_font_size(step, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.completion_popup_contains(event.position)
            && let Some(popup) = self.completion_popup_geometry()
        {
            let delta = event.delta.pixel_delta(popup.row_height).y.as_f32();
            if self.completion_viewport.scroll(
                delta,
                popup.row_height.as_f32(),
                self.suggest.completion_items.len(),
                popup.rows,
            ) {
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        let speed = cx.try_global::<Settings>().map_or(1.0, |settings| settings.scroll_speed);
        let lines = wheel_scroll_lines(&mut self.scroll_px, event.delta, self.line_height, speed);
        self.scroll_terminal(event, lines, application_only, cx);
    }

    pub(super) fn scroll_terminal(
        &mut self,
        event: &ScrollWheelEvent,
        lines: i32,
        application_only: bool,
        cx: &mut Context<Self>,
    ) {
        if lines == 0 {
            return;
        }
        let (point, _) = self.grid_point(event.position);
        let Some(session) = &self.session else { return };
        // 当前模式检查、编码和入队共享终端锁，退出备用屏不能插在检查与发送之间。
        let mut term = session.term.lock();
        let mode = *term.mode();
        if application_only && !mode.contains(TermMode::ALT_SCREEN) {
            return;
        }
        // 应用接管鼠标时滚轮也归应用（htop 列表滚动）；Shift 旁路回本地回滚。
        if !event.modifiers.shift && mode.intersects(TermMode::MOUSE_MODE) {
            let code =
                if lines > 0 { mouse_protocol::WHEEL_UP } else { mouse_protocol::WHEEL_DOWN };
            self.last_report_point = Some(point);
            let mods = mouse_protocol::ReportMods {
                shift: event.modifiers.shift,
                alt: event.modifiers.alt,
                control: event.modifiers.control,
            };
            if let Some(bytes) = mouse_protocol::report(&mode, point, code, true, mods) {
                // Preserve every report, but wake the transport once per wheel event.
                session.notifier.notify_mouse_report(
                    bytes,
                    term.mouse_input_generation(),
                    lines.unsigned_abs() as usize,
                );
            }
            return;
        }
        if mode.contains(TermMode::ALT_SCREEN) && mode.contains(TermMode::ALTERNATE_SCROLL) {
            // Pi's transcript uses paging keys; arrows edit its input. A saved
            // conversation is not evidence that Pi still owns the foreground.
            let agent = self
                .effective_program_status()
                .and_then(|status| status.app.as_deref())
                .map_or_else(
                    || {
                        super::runtime::runtime_chat_agent_kind(
                            self.running_program.as_deref(),
                            self.command_running_disproved,
                        )
                    },
                    crate::ai_agents::AgentKind::parse,
                );
            if let Some(key) = pi_wheel_paging_key(mode, agent, &event.modifiers, lines) {
                // One page per accumulated wheel event, regardless of line count.
                let bytes = crate::input::terminal_input::build_runtime_sequence(
                    key,
                    Default::default(),
                    1,
                    mode,
                );
                session.notifier.notify(bytes);
                return;
            }
            // 备用屏（less/vim）：滚轮翻译成方向键。
            let seq: &[u8] = if mode.contains(TermMode::APP_CURSOR) {
                if lines > 0 { b"\x1bOA" } else { b"\x1bOB" }
            } else if lines > 0 {
                b"\x1b[A"
            } else {
                b"\x1b[B"
            };
            let mut bytes = Vec::new();
            for _ in 0..lines.unsigned_abs() {
                bytes.extend_from_slice(seq);
            }
            session.notifier.notify(bytes);
        } else if !application_only {
            let (offset, history) = self
                .native_results
                .projection
                .borrow()
                .scroll_state()
                .unwrap_or((term.grid().display_offset(), term.history_size()));
            let target = (offset as i64 + i64::from(lines)).clamp(0, history as i64) as usize;
            if !self.native_results.scroll_to(target, &mut term) {
                term.scroll_display(Scroll::Delta(lines));
            }
            // Forwarded reports and keys leave the viewport unchanged. PTY output
            // schedules their redraw, while local scrolling needs one immediately.
            cx.notify();
        }
    }
}

fn pi_wheel_paging_key(
    mode: TermMode,
    agent: Option<crate::ai_agents::AgentKind>,
    modifiers: &gpui::Modifiers,
    lines: i32,
) -> Option<crate::runtime_api::RuntimeKey> {
    if agent != Some(crate::ai_agents::AgentKind::Pi)
        || !mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
        || mode.intersects(TermMode::MOUSE_MODE)
        || *modifiers != gpui::Modifiers::default()
        || lines == 0
    {
        return None;
    }
    Some(if lines > 0 {
        crate::runtime_api::RuntimeKey::PageUp
    } else {
        crate::runtime_api::RuntimeKey::PageDown
    })
}

/// Preserve fractional deltas across events. Wheel speed must not rescale
/// pixel-precise trackpad input, font zoom, or completion-list scrolling.
pub(super) fn wheel_scroll_lines(
    remainder: &mut f32,
    delta: gpui::ScrollDelta,
    line_height: Pixels,
    speed: f32,
) -> i32 {
    let pixels = delta.pixel_delta(line_height).y.as_f32();
    let pixels = match delta {
        gpui::ScrollDelta::Lines(_) => pixels * speed,
        gpui::ScrollDelta::Pixels(_) => pixels,
    };
    if !pixels.is_finite() {
        return 0;
    }
    let height = line_height.as_f32().max(1.0);
    *remainder += pixels;
    let lines = (*remainder / height).trunc() as i32;
    *remainder -= lines as f32 * height;
    lines
}

#[cfg(test)]
mod scrolling_tests {
    use super::{pi_wheel_paging_key, wheel_scroll_lines};
    use gpui::{ScrollDelta, point, px};

    #[test]
    fn pi_wheel_pages_only_without_application_mouse_reporting() {
        use crate::ai_agents::AgentKind;
        use crate::runtime_api::RuntimeKey;
        use pebrel_terminal::term::TermMode;
        let mode = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
        let modifiers = gpui::Modifiers::default();
        for (lines, key) in [(1, RuntimeKey::PageUp), (-3, RuntimeKey::PageDown)] {
            assert_eq!(
                pi_wheel_paging_key(mode, Some(AgentKind::Pi), &modifiers, lines),
                Some(key)
            );
        }
        for mode in [
            TermMode::empty(),
            TermMode::ALT_SCREEN,
            TermMode::ALTERNATE_SCROLL,
            mode | TermMode::MOUSE_REPORT_CLICK,
            mode | TermMode::MOUSE_DRAG,
            mode | TermMode::MOUSE_MOTION,
        ] {
            assert_eq!(pi_wheel_paging_key(mode, Some(AgentKind::Pi), &modifiers, 1), None);
        }
        for agent in [None, Some(AgentKind::Claude), Some(AgentKind::OhMyPi)] {
            assert_eq!(pi_wheel_paging_key(mode, agent, &modifiers, 1), None);
        }
        for modifiers in [
            gpui::Modifiers { shift: true, ..modifiers },
            gpui::Modifiers { control: true, ..modifiers },
            gpui::Modifiers { alt: true, ..modifiers },
            gpui::Modifiers { platform: true, ..modifiers },
        ] {
            assert_eq!(pi_wheel_paging_key(mode, Some(AgentKind::Pi), &modifiers, 1), None);
        }
        assert_eq!(pi_wheel_paging_key(mode, Some(AgentKind::Pi), &modifiers, 0), None);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn application_mouse_wheel_batches_reports_and_preserves_direction(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::startup_tests::{feed, open};
        use pebrel_terminal::event_loop::Msg;
        let (view, window, receiver) = open(cx);
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                feed(view, b"\x1b[?1049h\x1b[?1000h\x1b[?1006h");
                for (delta, code) in [(24.0, 64), (-24.0, 65)] {
                    view.on_scroll(
                        &gpui::ScrollWheelEvent {
                            delta: ScrollDelta::Lines(point(0.0, delta)),
                            position: point(px(0.0), px(0.0)),
                            ..Default::default()
                        },
                        window,
                        cx,
                    );
                    let Msg::Input(bytes) = receiver.try_recv().unwrap() else {
                        panic!("expected wheel input")
                    };
                    assert_eq!(bytes.as_ref(), format!("\x1b[<{code};1;1M").repeat(24).as_bytes());
                    assert!(receiver.try_recv().is_err(), "one event wakes the transport once");
                }
                feed(view, b"\x1b[?1049l");
                view.on_scroll_target(
                    &gpui::ScrollWheelEvent {
                        delta: ScrollDelta::Lines(point(0.0, 24.0)),
                        ..Default::default()
                    },
                    true,
                    window,
                    cx,
                );
                assert!(
                    receiver.try_recv().is_err(),
                    "stale application gestures cannot reach the primary shell"
                );
            });
        });
    }

    #[test]
    fn normal_wheel_speed_preserves_existing_steps() {
        let mut remainder = 0.0;
        assert_eq!(
            wheel_scroll_lines(&mut remainder, ScrollDelta::Lines(point(0.0, 3.0)), px(20.0), 1.0),
            3
        );
        assert_eq!(
            wheel_scroll_lines(&mut remainder, ScrollDelta::Lines(point(0.0, -3.0)), px(20.0), 2.0),
            -6
        );
        assert_eq!(remainder, 0.0);
    }

    #[test]
    fn slow_wheel_accumulates_without_dropping_small_inputs() {
        let mut remainder = 0.0;
        let lines: Vec<_> = (0..4)
            .map(|_| {
                wheel_scroll_lines(
                    &mut remainder,
                    ScrollDelta::Lines(point(0.0, 1.0)),
                    px(20.0),
                    0.25,
                )
            })
            .collect();
        assert_eq!(lines, [0, 0, 0, 1]);
        assert_eq!(remainder, 0.0);
    }

    #[test]
    fn trackpad_pixels_are_independent_of_wheel_speed_and_keep_direction() {
        for speed in [0.25, 1.0, 4.0] {
            let mut remainder = 0.0;
            let delta = ScrollDelta::Pixels(point(px(0.0), px(5.0)));
            assert_eq!(
                (0..4)
                    .map(|_| wheel_scroll_lines(&mut remainder, delta, px(20.0), speed))
                    .sum::<i32>(),
                1
            );
            let delta = ScrollDelta::Pixels(point(px(0.0), px(-20.0)));
            assert_eq!(wheel_scroll_lines(&mut remainder, delta, px(20.0), speed), -1);
            assert_eq!(remainder, 0.0);
        }
    }
}
