//! Markdown document groups: live editor leaves, split geometry and extraction.
//!
//! Document entities stay owned by the workspace while `pebrel_split` stores only
//! stable leaf IDs. This keeps drafts, undo history and dirty state alive while a
//! document moves between a standalone tab and a split group.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    Point, Styled as _, Window, canvas, div, px, relative,
};
use gpui_component::ActiveTheme as _;
use pebrel_split::{RemoveOutcome, SplitDirection, SplitTree};

use super::tab_drag::{self, DockTarget};
use super::{DocumentGroup, DocumentPane, NebulaWorkspace, TabMeta, WorkspaceTab};

pub(super) struct DocumentDrag {
    pub(super) tab: usize,
    pub(super) pane: u64,
    pub(super) press_x: f32,
    pub(super) press_y: f32,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) active: bool,
    pub(super) detach: bool,
}

impl NebulaWorkspace {
    pub(super) fn render_document_surface(
        &self,
        tab_ix: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        match self.tabs.get(tab_ix) {
            Some(WorkspaceTab::Document { view, pane_id, .. }) => {
                let store = self.split_bounds.clone();
                let key = (tab_ix, Vec::new());
                div()
                    .size_full()
                    .relative()
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                store.borrow_mut().insert(key.clone(), bounds);
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(self.render_document_leaf(tab_ix, *pane_id, view, false, cx))
                    .into_any_element()
            },
            Some(WorkspaceTab::DocumentGroup { group }) => {
                self.render_document_group_node(tab_ix, group, cx)
            },
            _ => div().into_any_element(),
        }
    }

    fn render_document_group_node(
        &self,
        tab_ix: usize,
        group: &DocumentGroup,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut path = Vec::new();
        self.render_document_node(tab_ix, group, &group.tree, &mut path, cx)
    }

    fn render_document_node(
        &self,
        tab_ix: usize,
        group: &DocumentGroup,
        node: &SplitTree<u64>,
        path: &mut Vec<bool>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let key = (tab_ix, path.clone());
        let store = self.split_bounds.clone();
        let probe = canvas(
            move |bounds, _, _| {
                store.borrow_mut().insert(key.clone(), bounds);
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0();

        match node {
            SplitTree::Leaf(id) => {
                let Some(pane) = group.panes.iter().find(|pane| pane.id == *id) else {
                    return div().into_any_element();
                };
                div()
                    .size_full()
                    .relative()
                    .child(probe)
                    .child(self.render_document_leaf(
                        tab_ix,
                        pane.id,
                        &pane.view,
                        group.panes.len() > 1,
                        cx,
                    ))
                    .into_any_element()
            },
            SplitTree::Split { direction, ratio, first, second, .. } => {
                let direction = *direction;
                let ratio = *ratio;
                path.push(false);
                let first_el = self.render_document_node(tab_ix, group, first, path, cx);
                path.pop();
                path.push(true);
                let second_el = self.render_document_node(tab_ix, group, second, path, cx);
                path.pop();

                let divider = match direction {
                    SplitDirection::LeftRight => div().w(px(pebrel_split::DIVIDER_GAP)).h_full(),
                    SplitDirection::TopBottom => div().h(px(pebrel_split::DIVIDER_GAP)).w_full(),
                }
                .flex_shrink_0()
                .bg(cx.theme().border.opacity(0.35));
                div()
                    .size_full()
                    .relative()
                    .flex()
                    .map(|element| match direction {
                        SplitDirection::LeftRight => element.flex_row(),
                        SplitDirection::TopBottom => element.flex_col(),
                    })
                    .child(probe)
                    .child(
                        div()
                            .min_w_0()
                            .min_h_0()
                            .map(|element| match direction {
                                SplitDirection::LeftRight => element.h_full().w(relative(ratio)),
                                SplitDirection::TopBottom => element.w_full().h(relative(ratio)),
                            })
                            .child(first_el),
                    )
                    .child(divider)
                    .child(div().flex_1().min_w_0().min_h_0().child(second_el))
                    .into_any_element()
            },
        }
    }

    fn render_document_leaf(
        &self,
        tab_ix: usize,
        pane_id: u64,
        view: &gpui::Entity<crate::gpui_shell::doc_tabs::DocTabView>,
        show_header: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let focused = self.tabs.get(tab_ix).is_some_and(|tab| match tab {
            WorkspaceTab::Document { pane_id: id, .. } => *id == pane_id,
            WorkspaceTab::DocumentGroup { group } => group.focused == pane_id,
            _ => false,
        });
        let custom_title = match self.tabs.get(tab_ix) {
            Some(WorkspaceTab::Document { pane_id: id, .. }) if *id == pane_id => {
                self.meta(tab_ix).custom_name
            },
            Some(WorkspaceTab::DocumentGroup { group }) => group
                .panes
                .iter()
                .find(|pane| pane.id == pane_id)
                .and_then(|pane| pane.custom_name.clone()),
            _ => None,
        };
        let title = custom_title.map(Into::into).unwrap_or_else(|| view.read(cx).tab_title());
        let header = div()
            .id(("document-header", pane_id as usize))
            .h(px(24.0))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .px_2()
            .text_sm()
            .text_color(if focused { cx.theme().foreground } else { cx.theme().muted_foreground })
            .bg(if focused {
                cx.theme().sidebar_accent.opacity(0.55)
            } else {
                cx.theme().muted.opacity(0.28)
            })
            .cursor_grab()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.focus_document_pane(tab_ix, pane_id, window, cx);
                    this.begin_document_drag(tab_ix, pane_id, event.position, cx);
                }),
            )
            .child(title);
        let body = div()
            .id(("document-body", pane_id as usize))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .relative()
            .child(view.clone());
        let surface = div().size_full().flex().flex_col().min_h_0().min_w_0();
        if show_header {
            surface.child(header).child(body).into_any_element()
        } else {
            surface.child(body).into_any_element()
        }
    }

    pub(super) fn document_dock_nav_at(&self, x: f32, y: f32) -> Option<DockTarget> {
        let area = self.active_document_area()?;
        let panes = self.document_pane_areas();
        tab_drag::dock_target_at(area, &panes, x, y)
    }

    pub(super) fn dock_document_tab_into_active(
        &mut self,
        source: usize,
        target: DockTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if source == self.active {
            return;
        }
        let target_ix_before = self.active;
        let target_valid = match self.tabs.get(target_ix_before) {
            Some(WorkspaceTab::Document { pane_id, .. }) => {
                target.pane.is_none_or(|pane| pane == *pane_id)
            },
            Some(WorkspaceTab::DocumentGroup { group }) => {
                target.pane.is_none_or(|pane| group.tree.contains(pane))
            },
            _ => false,
        };
        if !target_valid {
            return;
        }
        let target_ix =
            if source < target_ix_before { target_ix_before - 1 } else { target_ix_before };
        let Some((source_tab, source_meta)) = self.remove_tab_at(source) else { return };
        let Some((target_tab, target_meta)) = self.remove_tab_at(target_ix) else {
            return;
        };
        let mut source_group = match source_tab {
            WorkspaceTab::Document { pane_id, view, _subscription } => DocumentGroup {
                panes: vec![DocumentPane {
                    id: pane_id,
                    view,
                    _subscription,
                    custom_name: source_meta.custom_name,
                    color: source_meta.color,
                }],
                tree: SplitTree::leaf(pane_id),
                focused: pane_id,
            },
            WorkspaceTab::DocumentGroup { group } => group,
            _ => return,
        };
        let mut target_group = match target_tab {
            WorkspaceTab::Document { pane_id, view, _subscription } => DocumentGroup {
                panes: vec![DocumentPane {
                    id: pane_id,
                    view,
                    _subscription,
                    custom_name: target_meta.custom_name.clone(),
                    color: target_meta.color,
                }],
                tree: SplitTree::leaf(pane_id),
                focused: pane_id,
            },
            WorkspaceTab::DocumentGroup { group } => group,
            _ => return,
        };
        if let Some(pane) = target.pane {
            target_group
                .tree
                .dock_at_leaf(pane, source_group.tree, target.nav)
                .expect("validated document dock target must remain in the tree");
        } else {
            let previous =
                std::mem::replace(&mut target_group.tree, SplitTree::leaf(source_group.focused));
            target_group.tree = previous.joined(source_group.tree, target.nav);
        }
        target_group.panes.append(&mut source_group.panes);
        target_group.focused = source_group.focused;
        self.insert_tab_at(
            target_ix,
            WorkspaceTab::DocumentGroup { group: target_group },
            target_meta,
        );
        self.active = target_ix;
        self.focus_active(window, cx);
        self.sync_side_panel_to_active(true, cx);
        cx.notify();
    }

    pub(super) fn focus_document_pane(
        &mut self,
        tab_ix: usize,
        pane_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(WorkspaceTab::DocumentGroup { group }) = self.tabs.get_mut(tab_ix) else {
            return;
        };
        if group.panes.iter().any(|pane| pane.id == pane_id) {
            group.focused = pane_id;
            self.active = tab_ix;
            self.focus_active(window, cx);
            self.sync_side_panel_to_active(true, cx);
            cx.notify();
        }
    }

    pub(super) fn active_document_area(&self) -> Option<pebrel_split::Rect> {
        let tab = self.tabs.get(self.active)?;
        if !tab.is_document_surface() {
            return None;
        }
        let bounds = self.split_bounds.borrow().get(&(self.active, Vec::new())).copied()?;
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        (w > 0.0 && h > 0.0).then(|| {
            pebrel_split::Rect::new(f32::from(bounds.origin.x), f32::from(bounds.origin.y), w, h)
        })
    }

    pub(super) fn document_pane_areas(&self) -> Vec<(u64, pebrel_split::Rect)> {
        let Some(area) = self.active_document_area() else { return Vec::new() };
        match self.tabs.get(self.active) {
            Some(WorkspaceTab::Document { pane_id, .. }) => vec![(*pane_id, area)],
            Some(WorkspaceTab::DocumentGroup { group }) => {
                group.tree.layout(area, 1.0, 1.0, pebrel_split::DIVIDER_GAP, false).panes
            },
            _ => Vec::new(),
        }
    }

    pub(super) fn document_drag_capture(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let moves = owner.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = moves.update(cx, |this, cx| {
                            if this.document_drag.is_some() {
                                this.update_document_drag(event, cx);
                            }
                        });
                    }
                });
                let ups = owner.clone();
                window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, window, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        let handled = ups
                            .update(cx, |this, cx| {
                                this.release_document_drag(event.position, window, cx)
                            })
                            .unwrap_or(false);
                        if handled {
                            cx.stop_propagation();
                        }
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn document_drag_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let drag = self.document_drag.as_ref().filter(|drag| drag.active)?;
        let _ = (drag.x, drag.y, drag.detach);
        Some(div().absolute().inset_0().occlude().into_any_element())
    }

    pub(super) fn begin_document_drag(
        &mut self,
        tab: usize,
        pane: u64,
        position: Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.tabs.get(tab), Some(WorkspaceTab::DocumentGroup { group }) if group.panes.len() > 1 && group.tree.contains(pane))
        {
            return;
        }
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        self.document_drag = Some(DocumentDrag {
            tab,
            pane,
            press_x: x,
            press_y: y,
            x,
            y,
            active: false,
            detach: false,
        });
        cx.notify();
    }

    pub(super) fn update_document_drag(
        &mut self,
        event: &gpui::MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            if self.document_drag.as_ref().is_some_and(|drag| !drag.active) {
                self.document_drag = None;
                cx.notify();
            }
            return;
        }
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let area = self.active_document_area();
        let Some(drag) = self.document_drag.as_mut() else { return };
        drag.x = x;
        drag.y = y;
        if !drag.active
            && ((x - drag.press_x).abs() >= super::TAB_DRAG_THRESHOLD
                || (y - drag.press_y).abs() >= super::TAB_DRAG_THRESHOLD)
        {
            drag.active = true;
        }
        if drag.active {
            drag.detach = area.is_none_or(|area| !area.contains(x, y));
            cx.notify();
        }
    }

    pub(super) fn release_document_drag(
        &mut self,
        position: Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.document_drag.take() else { return false };
        if !drag.active {
            cx.notify();
            return false;
        }
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        if self.active_document_area().is_some_and(|area| !area.contains(x, y)) {
            self.detach_document_pane(drag.tab, drag.pane, window, cx);
        }
        cx.notify();
        true
    }

    fn detach_document_pane(
        &mut self,
        tab_ix: usize,
        pane_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (pane, remaining) = {
            let Some(WorkspaceTab::DocumentGroup { group }) = self.tabs.get_mut(tab_ix) else {
                return;
            };
            let outcome = group.tree.remove_leaf(pane_id);
            let RemoveOutcome::Collapsed(next_focus) = outcome else { return };
            group.focused = next_focus;
            let Some(index) = group.panes.iter().position(|pane| pane.id == pane_id) else {
                return;
            };
            let pane = group.panes.remove(index);
            (pane, group.panes.len())
        };
        let DocumentPane { id, view, _subscription, custom_name, color } = pane;
        let at = tab_ix + 1;
        self.insert_tab_at(
            at,
            WorkspaceTab::Document { pane_id: id, view, _subscription },
            TabMeta { custom_name, color, ..TabMeta::default() },
        );
        if remaining == 1 {
            self.collapse_single_document_group(tab_ix, cx);
        }
        self.active = at;
        self.focus_active(window, cx);
        self.reveal_active_tab();
        self.sync_side_panel_to_active(true, cx);
    }

    fn collapse_single_document_group(&mut self, tab_ix: usize, cx: &mut Context<Self>) {
        let Some(WorkspaceTab::DocumentGroup { group }) = self.tabs.get_mut(tab_ix) else { return };
        if group.panes.len() != 1 {
            return;
        }
        let pane = group.panes.pop().unwrap();
        let group_meta = self.meta(tab_ix);
        self.tabs[tab_ix] = WorkspaceTab::Document {
            pane_id: pane.id,
            view: pane.view,
            _subscription: pane._subscription,
        };
        if let Some(meta) = self.tab_meta.get_mut(tab_ix) {
            if meta.custom_name.is_none() {
                meta.custom_name = pane.custom_name.or(group_meta.custom_name);
            }
            if meta.color.is_none() {
                meta.color = pane.color.or(group_meta.color);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pebrel_split::SplitNav;

    #[test]
    fn document_group_tree_keeps_source_order_when_joining_and_extracting() {
        let mut tree = SplitTree::leaf(10_u64);
        assert!(tree.dock_at_leaf(10, SplitTree::leaf(20), SplitNav::Right).is_ok());
        assert_eq!(tree.leaves(), [10, 20]);
        assert_eq!(tree.remove_leaf(20), RemoveOutcome::Collapsed(10));
        assert_eq!(tree.leaves(), [10]);
    }

    #[test]
    fn document_dock_target_uses_the_hovered_leaf_edge() {
        let area = pebrel_split::Rect::new(0.0, 0.0, 1000.0, 600.0);
        let panes = [
            (10, pebrel_split::Rect::new(0.0, 0.0, 499.0, 600.0)),
            (20, pebrel_split::Rect::new(501.0, 0.0, 499.0, 600.0)),
        ];
        assert_eq!(
            tab_drag::dock_target_at(area, &panes, 520.0, 300.0),
            Some(DockTarget { pane: Some(20), nav: SplitNav::Left })
        );
        assert_eq!(
            tab_drag::dock_target_at(area, &panes, 995.0, 300.0),
            Some(DockTarget { pane: None, nav: SplitNav::Right })
        );
    }
}
