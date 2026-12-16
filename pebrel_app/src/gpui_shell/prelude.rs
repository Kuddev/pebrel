//! 业务视图只从这里导入获准使用的第三方组件。
//!
//! 简单组件直接复用；只有需要承载 Nebula 业务合同的组件才在本 crate 中封装。

// 这些导出是受控的业务入口，未被当前验收页使用的组件仍应保留，避免业务代码
// 重新从上游散落导入而绕过升级边界。
#[allow(unused_imports)]
pub use gpui_component::{
    ActiveTheme as _, Colorize as _, Disableable as _, Icon, IconName, InteractiveElementExt as _,
    Selectable as _, Sizable as _, StyledExt as _, TitleBar,
    alert::{Alert, AlertVariant},
    button::{Button, ButtonVariant, ButtonVariants as _},
    checkbox::Checkbox,
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    dialog::{
        Dialog, DialogAction, DialogButtonProps, DialogClose, DialogDescription, DialogFooter,
    },
    dock::{
        DockArea, DockAreaState, DockItem, Panel, PanelControl, PanelEvent, PanelState, TabPanel,
    },
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu},
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
    scroll::ScrollableElement as _,
    select::{Select, SelectState},
    sidebar::{Sidebar, SidebarGroup, SidebarMenu, SidebarMenuItem},
    slider::{Slider, SliderEvent, SliderState},
    spinner::Spinner,
    switch::Switch,
    tab::{Tab, TabBar},
    tooltip::Tooltip,
    v_flex,
};

pub use gpui_component::IndexPath;
pub use gpui_component::WindowExt as _;

// 上面那批 trait 是 `as _` 导出的：`prelude::*` 的使用者能拿到方法，但 `as _`
// 抹掉了名字，别处再 `use prelude::ActiveTheme` 就找不到。只导入具体几项、
// 不 glob 的模块（如 `terminal::view`）需要具名版本，这里补上——两种导出并存，
// 现有的 glob 用法不受影响。
pub use gpui_component::{ActiveTheme, Colorize};

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div, px, relative,
};
use gpui_component::dialog::{CancelDialog, ConfirmDialog};

const CONFIRM_DIALOG_WIDTH: f32 = 420.0;
const CONFIRM_DIALOG_HORIZONTAL_PADDING: f32 = 22.0;
const CONFIRM_DIALOG_TOP_PADDING: f32 = 20.0;
const CONFIRM_DIALOG_BOTTOM_PADDING: f32 = 18.0;
const CONFIRM_DIALOG_BASE_HEIGHT: f32 = 118.0;
const CONFIRM_DIALOG_BODY_FONT_SIZE: f32 = 13.5;
const CONFIRM_DIALOG_BODY_LINE_HEIGHT: f32 = 21.0;

#[derive(gpui::IntoElement)]
struct DialogKeycap {
    label: &'static str,
    variant: Option<ButtonVariant>,
}

impl RenderOnce for DialogKeycap {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (bg, border, fg) = match self.variant {
            Some(ButtonVariant::Danger) => {
                let ink = theme.danger_foreground;
                (ink.opacity(0.16), ink.opacity(0.28), ink.opacity(0.92))
            },
            Some(ButtonVariant::Primary) => {
                let ink = theme.button_primary_foreground;
                (ink.opacity(0.12), ink.opacity(0.24), ink.opacity(0.88))
            },
            _ => (theme.foreground.opacity(0.05), theme.border, theme.muted_foreground),
        };
        div()
            .px(px(5.0))
            .py(px(1.5))
            .rounded(px(4.0))
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .font_family(theme.mono_font_family.clone())
            .text_size(px(10.5))
            .line_height(relative(1.0))
            .child(self.label)
    }
}

pub(crate) fn dialog_keycap(
    label: &'static str,
    variant: Option<ButtonVariant>,
) -> impl IntoElement {
    DialogKeycap { label, variant }
}

fn modal_dialog_width(window: &Window) -> f32 {
    CONFIRM_DIALOG_WIDTH.min((f32::from(window.viewport_size().width) - 32.0).max(240.0))
}

fn confirm_body_height(description: SharedString, window: &Window) -> f32 {
    let available_width =
        (modal_dialog_width(window) - CONFIRM_DIALOG_HORIZONTAL_PADDING * 2.0).max(1.0);
    let text_style = window.text_style();
    window
        .text_system()
        .shape_text(
            description.clone(),
            px(CONFIRM_DIALOG_BODY_FONT_SIZE),
            &[text_style.to_run(description.len())],
            Some(px(available_width)),
            None,
        )
        .map(|lines| {
            lines
                .iter()
                .map(|line| f32::from(line.size(px(CONFIRM_DIALOG_BODY_LINE_HEIGHT)).height))
                .sum::<f32>()
                .max(CONFIRM_DIALOG_BODY_LINE_HEIGHT)
        })
        .unwrap_or_else(|error| {
            log::warn!("Could not measure confirmation text: {error}");
            description.lines().count().max(1) as f32 * CONFIRM_DIALOG_BODY_LINE_HEIGHT
        })
}

/// gpui-component 0.5.2 默认把 Dialog 放在视口高度的 1/10；旧 GPUI 壳则
/// 使用居中模态几何。这里集中维持统一圆角和居中定位，同时保留窄窗口限幅。
pub fn center_modal_dialog(dialog: Dialog, window: &Window, estimated_height: f32) -> Dialog {
    let viewport = window.viewport_size();
    let width = modal_dialog_width(window);
    let margin_top = ((f32::from(viewport.height) - estimated_height) * 0.5).max(16.0);

    dialog
        .width(px(width))
        .margin_top(px(margin_top))
        .rounded(px(12.0))
        .pt(px(CONFIRM_DIALOG_TOP_PADDING))
        .pb(px(CONFIRM_DIALOG_BOTTOM_PADDING))
        .px(px(CONFIRM_DIALOG_HORIZONTAL_PADDING))
}

/// 构造与旧 GPUI 壳一致的确认框。显式 footer 是必要的：固定依赖版本的普通
/// Dialog 不会仅凭 button_props 生成按钮。动作必须绑在真实 Button 上；该版本
/// Button 在按下时会 prevent_default，依赖父容器 click 会让鼠标确认和取消都失效。
pub fn confirm_dialog(
    dialog: Dialog,
    window: &mut Window,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    ok_text: impl Into<SharedString>,
    cancel_text: impl Into<SharedString>,
    ok_variant: ButtonVariant,
) -> Dialog {
    let title = title.into();
    let description = description.into();
    let ok_text = ok_text.into();
    let cancel_text = cancel_text.into();

    let estimated_height =
        CONFIRM_DIALOG_BASE_HEIGHT + confirm_body_height(description.clone(), window);

    let content_description = description.clone();
    center_modal_dialog(dialog, window, estimated_height)
        .close_button(false)
        // 新 Dialog 的遮罩点击与 Esc 共用 on_cancel 合同，不能为了旧版几何
        // 关闭这项交互，否则业务取消回调也不会执行。
        .overlay_closable(true)
        .title(div().text_size(px(15.0)).font_semibold().line_height(relative(1.3)).child(title))
        .content(move |content, _, _| {
            content.child(
                DialogDescription::new()
                    .text_size(px(CONFIRM_DIALOG_BODY_FONT_SIZE))
                    .line_height(relative(1.55))
                    .child(content_description.clone()),
            )
        })
        .footer(
            DialogFooter::new()
                .w_full()
                .gap(px(10.0))
                .child(
                    Button::new("confirm-cancel")
                        .debug_selector(|| "confirm-dialog-cancel".to_owned())
                        .aria_label(cancel_text.clone())
                        .flex_1()
                        .min_w_0()
                        .h(px(34.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .with_variant(ButtonVariant::Secondary)
                        .child(
                            h_flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .text_size(px(13.0))
                                .font_medium()
                                .line_height(relative(1.0))
                                .child(cancel_text.clone())
                                .child(dialog_keycap("Esc", None)),
                        )
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(CancelDialog), cx);
                        }),
                )
                .child(
                    Button::new("confirm-ok")
                        .debug_selector(|| "confirm-dialog-ok".to_owned())
                        .aria_label(ok_text.clone())
                        .flex_1()
                        .min_w_0()
                        .h(px(34.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .with_variant(ok_variant)
                        .child(
                            h_flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .text_size(px(13.0))
                                .font_medium()
                                .line_height(relative(1.0))
                                .child(ok_text.clone())
                                .child(dialog_keycap("↵", Some(ok_variant))),
                        )
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ConfirmDialog), cx);
                        }),
                ),
        )
        .button_props(
            DialogButtonProps::default()
                .ok_text(ok_text)
                .ok_variant(ok_variant)
                .cancel_text(cancel_text)
                .show_cancel(true),
        )
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        AppContext as _, Context, IntoElement, Modifiers, Render, TestAppContext, Window, div,
        point,
    };
    use gpui_component::{Root, WindowExt as _};

    use super::*;

    #[derive(Default)]
    struct ConfirmDialogProbe;

    impl Render for ConfirmDialogProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().children(Root::render_dialog_layer(window, cx))
        }
    }

    #[gpui::test]
    fn confirm_dialog_mouse_buttons_dispatch_cancel_and_confirm(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            // Test button dispatch at the settled layout. The dialog's slide-in
            // animation otherwise moves the hit target between mouse down/up.
            cx.set_reduce_motion(true);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| ConfirmDialogProbe);
            Root::new(view, window, cx)
        });

        let confirmed = Rc::new(Cell::new(false));
        let cancelled = Rc::new(Cell::new(false));
        let open_dialog = |cx: &mut gpui::VisualTestContext| {
            let confirmed = confirmed.clone();
            let cancelled = cancelled.clone();
            cx.update(|window, cx| {
                window.open_dialog(cx, move |dialog, window, _| {
                    confirm_dialog(
                        dialog,
                        window,
                        "Confirm action?",
                        "example.test:22\n\nSHA256:verify-me\n\nChoose an action.",
                        "Confirm",
                        "Cancel",
                        ButtonVariant::Primary,
                    )
                    .on_ok({
                        let confirmed = confirmed.clone();
                        move |_, _, _| {
                            confirmed.set(true);
                            true
                        }
                    })
                    .on_cancel({
                        let cancelled = cancelled.clone();
                        move |_, _, _| {
                            cancelled.set(true);
                            true
                        }
                    })
                });
            });
            cx.update(|window, cx| {
                let _ = window.draw(cx);
            });
        };

        open_dialog(cx);
        let cancel = cx.debug_bounds("confirm-dialog-cancel").expect("cancel button bounds");
        let ok = cx.debug_bounds("confirm-dialog-ok").expect("confirm button bounds");
        let width_delta = (f32::from(cancel.size.width) - f32::from(ok.size.width)).abs();
        assert!(width_delta <= 2.0, "确认框按钮只能有像素吸附造成的微小宽度差异");
        cx.simulate_click(
            point(
                cancel.origin.x + cancel.size.width * 0.5,
                cancel.origin.y + cancel.size.height * 0.5,
            ),
            Modifiers::default(),
        );
        assert!(cancelled.get(), "鼠标点击取消必须派发 Dialog 的取消动作");
        assert!(!confirmed.get());

        open_dialog(cx);
        let ok = cx.debug_bounds("confirm-dialog-ok").expect("confirm button bounds");
        cx.simulate_click(
            point(ok.origin.x + ok.size.width * 0.5, ok.origin.y + ok.size.height * 0.5),
            Modifiers::default(),
        );
        assert!(confirmed.get(), "鼠标点击确认必须派发 Dialog 的确认动作");
    }

    #[gpui::test]
    fn confirm_dialog_measurement_preserves_explicit_and_wrapped_lines(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| ConfirmDialogProbe);
            Root::new(view, window, cx)
        });
        cx.update(|window, _| {
            assert_eq!(confirm_body_height("".into(), window), CONFIRM_DIALOG_BODY_LINE_HEIGHT);
            assert_eq!(confirm_body_height("Host".into(), window), CONFIRM_DIALOG_BODY_LINE_HEIGHT);
            for description in ["Host\n\nFingerprint", "Host\r\n\r\nFingerprint"] {
                assert_eq!(
                    confirm_body_height(description.into(), window),
                    3.0 * CONFIRM_DIALOG_BODY_LINE_HEIGHT,
                );
            }
            let wrapped = "Verify this fingerprint through a trusted channel. ".repeat(20);
            assert!(confirm_body_height(wrapped.into(), window) > CONFIRM_DIALOG_BODY_LINE_HEIGHT);
        });
    }
}
