//! 设置页的细滚动条：导航随侧栏悬停显示，可见滑块和拖拽热区分别定尺寸。

use gpui::{Bounds, Pixels, ScrollHandle, canvas, fill, point, size};

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    Navigation,
    Content,
}

struct Geometry {
    top: f32,
    thumb_top: f32,
    thumb_height: f32,
    travel: f32,
    max_scroll: f32,
}

impl Geometry {
    fn from_handle(handle: &ScrollHandle) -> Option<Self> {
        let bounds = handle.bounds();
        let viewport = f32::from(bounds.size.height);
        let max_scroll = f32::from(handle.max_offset().y);
        let track = (viewport - 8.0).max(0.0);
        if max_scroll <= 0.0 || track <= 0.0 {
            return None;
        }
        let thumb_height = (track * viewport / (viewport + max_scroll)).max(24.0).min(track);
        let travel = track - thumb_height;
        let top = f32::from(bounds.top()) + 4.0;
        let scroll = (-f32::from(handle.offset().y)).clamp(0.0, max_scroll);
        Some(Self {
            top,
            thumb_top: top + travel * scroll / max_scroll,
            thumb_height,
            travel,
            max_scroll,
        })
    }

    fn scroll_at(&self, y: f32, grab: f32) -> f32 {
        if self.travel <= 0.0 {
            return 0.0;
        }
        ((y - self.top - grab) / self.travel).clamp(0.0, 1.0) * self.max_scroll
    }
}

impl SettingsPane {
    fn settings_scroll_handle(&self, region: Region) -> &ScrollHandle {
        match region {
            Region::Navigation => &self.nav_scroll,
            Region::Content => &self.content_scroll,
        }
    }

    pub(super) fn render_settings_scrollbar(
        &self,
        region: Region,
        right: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = match region {
            Region::Navigation => "settings-nav-scrollbar",
            Region::Content => "settings-content-scrollbar",
        };
        let handle = self.settings_scroll_handle(region).clone();
        let dragging = self.settings_scroll_drag.is_some_and(|(active, _)| active == region);
        let color = cx.theme().tokens.scrollbar_thumb_hover;
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(right))
            .w(px(16.0))
            .when(region == Region::Navigation && !dragging, |bar| {
                bar.invisible().group_hover("settings-sidebar", |style| style.visible())
            })
            // 悬停只改变绘制，不广播设置状态变化，避免触发无关表单观察者。
            .on_hover(|_, window, _| window.refresh())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let handle = this.settings_scroll_handle(region);
                    let Some(geometry) = Geometry::from_handle(handle) else { return };
                    let y = f32::from(event.position.y);
                    let grab = if (geometry.thumb_top..=geometry.thumb_top + geometry.thumb_height)
                        .contains(&y)
                    {
                        y - geometry.thumb_top
                    } else {
                        geometry.thumb_height / 2.0
                    };
                    let offset = handle.offset();
                    handle.set_offset(point(offset.x, px(-geometry.scroll_at(y, grab))));
                    this.settings_scroll_drag = Some((region, grab));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .size_full()
                    .debug_selector(move || format!("{id}-thumb"))
                    // 在布局之后读取 ScrollHandle，首帧和窗口缩放时使用真实视口尺寸。
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds: Bounds<Pixels>, _, window, _| {
                                if region == Region::Content
                                    && !dragging
                                    && !bounds.contains(&window.mouse_position())
                                {
                                    return;
                                }
                                let Some(geometry) = Geometry::from_handle(&handle) else { return };
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            point(bounds.right() - px(8.0), px(geometry.thumb_top)),
                                            size(px(4.0), px(geometry.thumb_height)),
                                        ),
                                        color,
                                    )
                                    .corner_radii(px(2.0)),
                                );
                            },
                        )
                        .size_full(),
                    ),
            )
    }

    pub(super) fn settings_scrollbar_drag_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // 拖动期间覆盖正文，防止滑出细轨道后误选表单；松开、失焦或 Escape 都结束拖动。
        div()
            .id("settings-scrollbar-drag")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.settings_scroll_drag = None;
                    cx.notify();
                    return;
                }
                let Some((region, grab)) = this.settings_scroll_drag else { return };
                let handle = this.settings_scroll_handle(region);
                if let Some(geometry) = Geometry::from_handle(handle) {
                    let offset = handle.offset();
                    handle.set_offset(point(
                        offset.x,
                        px(-geometry.scroll_at(f32::from(event.position.y), grab)),
                    ));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_scroll_drag = None;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_scroll_drag = None;
                    cx.notify();
                }),
            )
    }
}
