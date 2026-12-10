//! Pure workspace geometry shared by rendering, titlebar seams and split tests.

use gpui::{Bounds, Pixels, px, size};
use pebrel_split::{DIVIDER_GAP, SplitDirection, SplitNav, SplitTree};

/// GPUI `Bounds` → `pebrel_split::Rect`（同为窗口逻辑像素坐标系）。
pub(crate) fn to_split_rect(bounds: &Bounds<Pixels>) -> pebrel_split::Rect {
    pebrel_split::Rect::new(
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SplitDragVisual {
    pub(crate) divider: pebrel_split::Rect,
    pub(crate) close_area: Option<pebrel_split::Rect>,
}

/// Compute the cheap split-drag overlay without changing either pane's layout.
/// `close_target` uses [`pebrel_split::drag_close_target`] semantics: `false`
/// is the first (left/top) child, `true` the second (right/bottom) child.
pub(crate) fn split_drag_visual_geometry(
    direction: SplitDirection,
    viewport: pebrel_split::Rect,
    preview_ratio: f32,
    close_target: Option<bool>,
) -> SplitDragVisual {
    let usable = match direction {
        SplitDirection::LeftRight => (viewport.w - DIVIDER_GAP).max(0.0),
        SplitDirection::TopBottom => (viewport.h - DIVIDER_GAP).max(0.0),
    };
    let split = usable * preview_ratio.clamp(0.0, 1.0);
    let divider = match direction {
        SplitDirection::LeftRight => {
            pebrel_split::Rect::new(viewport.x + split, viewport.y, DIVIDER_GAP, viewport.h)
        },
        SplitDirection::TopBottom => {
            pebrel_split::Rect::new(viewport.x, viewport.y + split, viewport.w, DIVIDER_GAP)
        },
    };
    let close_area = close_target.map(|second| match (direction, second) {
        (SplitDirection::LeftRight, false) => {
            pebrel_split::Rect::new(viewport.x, viewport.y, split, viewport.h)
        },
        (SplitDirection::LeftRight, true) => pebrel_split::Rect::new(
            divider.x + divider.w,
            viewport.y,
            (viewport.w - split - divider.w).max(0.0),
            viewport.h,
        ),
        (SplitDirection::TopBottom, false) => {
            pebrel_split::Rect::new(viewport.x, viewport.y, viewport.w, split)
        },
        (SplitDirection::TopBottom, true) => pebrel_split::Rect::new(
            viewport.x,
            divider.y + divider.h,
            viewport.w,
            (viewport.h - split - divider.h).max(0.0),
        ),
    });
    SplitDragVisual { divider, close_area }
}

/// 侧栏分界线在终端卡 canvas 里绘制，但视觉上属于整个窗口 chrome。
/// 返回窗口坐标中的一条连续矩形，避免标题栏与正文各画一段产生缩放接缝。
pub(crate) fn pane_card_divider_bounds(
    bounds: Bounds<Pixels>,
    divider: f32,
    scale_factor: f32,
) -> Option<Bounds<Pixels>> {
    // x=0 表示终端左侧已经没有侧栏（顶部 tab 或折叠终态），贴边线没有分隔意义。
    if divider <= 0.0 || bounds.origin.x <= px(0.0) {
        return None;
    }

    let scale = scale_factor.max(1.0);
    // Keep the default a physical hairline; wider custom dividers retain logical scaling.
    let physical_width = if divider <= 1.0 { 1.0 } else { (divider * scale).round() };
    let width = physical_width.max(1.0) / scale;
    let height = bounds.size.height + bounds.origin.y;
    let mut origin = bounds.origin;
    origin.y = px(0.0);
    Some(Bounds::new(origin, size(px(width), height)))
}

/// 纯树手术（dock 的核心）：把 `source` 整树挂到 `target` 树的 `nav` 侧，
/// 根级 50/50 分割（旧壳 `dock_tab_into_active` 的布局公式）。
pub(crate) fn dock_tree(
    target: SplitTree<u64>,
    source: SplitTree<u64>,
    nav: SplitNav,
) -> SplitTree<u64> {
    target.joined(source, nav)
}
