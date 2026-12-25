use super::*;
use crate::gpui_shell::wallpaper::workspace_strip::WorkspaceStrip;
use crate::{
    gpui_shell::{
        assets::nav as nav_icons,
        settings_pane::SETTINGS_NAV_WIDTH,
        widgets::{TOOLBAR_BUTTON_SIZE, TOOLBAR_ICON_SIZE, toolbar_button},
    },
    i18n::Message,
    platform::window_chrome::TitleBarLayout,
};
use gpui::{
    AnyElement, ClickEvent, Decorations, ParentElement, RenderOnce, StyleRefinement, Styled,
    WindowControlArea,
};

/// 标题栏右侧按钮的唯一布局基准：
/// - 工具按钮 32×32、rounded(6)、组内间距 4px（中心距 36px）
/// - 工具组与窗口控制组间距 16px（保持可拖拽，且视觉清晰分组）
/// - 窗口控制三键遵循桌面热角（Fitts's Law）：44px 宽 × 标题栏全高贴顶、彼此紧挨无死区、
///   关闭键紧贴最右上角（top = 0, right = 0），图标保持与工具组一致的 16px 描边并水平中线对齐。
///   （总宽 16 + 44×3 = 148px，确保 440px 最小窗宽下单标签不溢出。）
pub(super) const TITLE_BAR_BUTTON_GAP: f32 = 4.0;
pub(super) const TITLE_BAR_GROUP_GAP: f32 = 16.0;
pub(super) const WINDOW_CONTROL_WIDTH: f32 = 44.0;

/// 非 macOS 平台下「组间空隙 + 三枚贴边窗口控制按钮」占用的固定横向宽度。
pub(super) const WINDOW_CONTROLS_RESERVE_W: f32 =
    if cfg!(target_os = "macos") || cfg!(target_family = "wasm") {
        0.0
    } else {
        TITLE_BAR_GROUP_GAP + WINDOW_CONTROL_WIDTH * 3.0
    };

fn title_bar_height(_density: pebrel_settings::DensityName) -> f32 {
    // Content density must not compress the application chrome.
    48.0
}

type CloseWindowHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct TitleBarDragState {
    should_move: bool,
}

impl Render for TitleBarDragState {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[derive(IntoElement)]
struct WorkspaceTitleBar {
    style: StyleRefinement,
    children: Vec<AnyElement>,
    on_close_window: Option<CloseWindowHandler>,
}

impl WorkspaceTitleBar {
    fn new() -> Self {
        Self { style: StyleRefinement::default(), children: Vec::new(), on_close_window: None }
    }

    fn on_close_window(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close_window = Some(Rc::new(handler));
        self
    }
}

impl Styled for WorkspaceTitleBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for WorkspaceTitleBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for WorkspaceTitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        let is_web = cfg!(target_family = "wasm");
        let is_linux = cfg!(target_os = "linux");
        let is_macos = cfg!(target_os = "macos");
        let has_window_controls = !is_macos && !is_web;

        let state = window.use_state(cx, |_, _| TitleBarDragState { should_move: false });

        div().flex_shrink_0().child(
            div()
                .id("title-bar")
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(48.0))
                .bg(cx.theme().title_bar)
                .refine_style(&self.style)
                .child(
                    h_flex()
                        .id("bar")
                        .h_full()
                        .justify_between()
                        .flex_shrink_0()
                        .flex_1()
                        .min_w_0()
                        .when(has_window_controls, |this| this.pr(px(TITLE_BAR_GROUP_GAP)))
                        .when(is_linux, |this| {
                            this.on_double_click(|_, window, _| window.zoom_window())
                        })
                        .when(is_macos, |this| {
                            this.on_double_click(|_, window, _| window.titlebar_double_click())
                        })
                        .on_mouse_down_out(window.listener_for(&state, |state, _, _, _| {
                            state.should_move = false;
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            window.listener_for(&state, |state, _, _, _| {
                                state.should_move = true;
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            window.listener_for(&state, |state, _, _, _| {
                                state.should_move = false;
                            }),
                        )
                        .on_mouse_move(window.listener_for(&state, |state, _, window, _| {
                            if state.should_move {
                                state.should_move = false;
                                window.start_window_move();
                            }
                        }))
                        .when(!is_web, |this| {
                            this.window_control_area(WindowControlArea::Drag)
                                .when(window.is_fullscreen(), |this| this.pl_3())
                                .when(is_linux && is_client_decorated, |this| {
                                    this.child(
                                        div()
                                            .top_0()
                                            .left_0()
                                            .absolute()
                                            .size_full()
                                            .h_full()
                                            .on_mouse_down(
                                                MouseButton::Right,
                                                move |ev, window, _| {
                                                    window.show_window_menu(ev.position)
                                                },
                                            ),
                                    )
                                })
                        })
                        .children(self.children),
                )
                .child(WindowControls { on_close_window: self.on_close_window }),
        )
    }
}

#[derive(Clone)]
enum WindowControlKind {
    Minimize,
    Maximize,
    Restore,
    Close(Option<CloseWindowHandler>),
}

impl WindowControlKind {
    fn id(&self) -> &'static str {
        match self {
            Self::Minimize => "window-control-minimize",
            Self::Maximize => "window-control-maximize",
            Self::Restore => "window-control-restore",
            Self::Close(_) => "window-control-close",
        }
    }

    fn debug_name(&self) -> &'static str {
        match self {
            Self::Minimize => "window-control-minimize",
            Self::Maximize | Self::Restore => "window-control-maximize",
            Self::Close(_) => "window-control-close",
        }
    }

    fn icon_path(&self) -> &'static str {
        match self {
            Self::Minimize => nav_icons::WINDOW_MINIMIZE,
            Self::Maximize => nav_icons::WINDOW_MAXIMIZE,
            Self::Restore => nav_icons::WINDOW_RESTORE,
            Self::Close(_) => nav_icons::WINDOW_CLOSE,
        }
    }

    fn area(&self) -> WindowControlArea {
        match self {
            Self::Minimize => WindowControlArea::Min,
            Self::Maximize | Self::Restore => WindowControlArea::Max,
            Self::Close(_) => WindowControlArea::Close,
        }
    }

    fn is_close(&self) -> bool {
        matches!(self, Self::Close(_))
    }
}

#[derive(IntoElement)]
struct WindowControlButton {
    kind: WindowControlKind,
}

impl RenderOnce for WindowControlButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_linux = cfg!(target_os = "linux");
        let is_windows = cfg!(target_os = "windows");
        let is_dark = cx.theme().mode.is_dark();
        let is_close = self.kind.is_close();
        let fg = cx.theme().secondary_foreground;
        let hover_fg = if is_close { cx.theme().danger_foreground } else { fg };
        let hover_bg = if is_close {
            cx.theme().danger
        } else if is_dark {
            cx.theme().secondary.lighten(0.1).opacity(0.8)
        } else {
            cx.theme().secondary.darken(0.1).opacity(0.8)
        };
        let active_bg = if is_close {
            cx.theme().danger_active
        } else if is_dark {
            cx.theme().secondary.lighten(0.2).opacity(0.8)
        } else {
            cx.theme().secondary.darken(0.2).opacity(0.8)
        };
        let kind = self.kind.clone();
        let debug_name = self.kind.debug_name();

        div()
            .id(self.kind.id())
            .debug_selector(move || debug_name.to_owned())
            .flex()
            .w(px(WINDOW_CONTROL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(fg)
            .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
            .active(move |style| style.bg(active_bg).text_color(hover_fg))
            .when(is_windows, |this| this.window_control_area(self.kind.area()))
            .when(is_linux, |this| {
                this.on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    match &kind {
                        WindowControlKind::Minimize => window.minimize_window(),
                        WindowControlKind::Maximize | WindowControlKind::Restore => {
                            window.zoom_window()
                        },
                        WindowControlKind::Close(handler) => {
                            if let Some(f) = handler.clone() {
                                f(&ClickEvent::default(), window, cx);
                            } else {
                                window.remove_window();
                            }
                        },
                    }
                })
            })
            .child(Icon::new(Icon::empty()).path(self.kind.icon_path()).size(px(TOOLBAR_ICON_SIZE)))
    }
}

#[derive(IntoElement)]
struct WindowControls {
    on_close_window: Option<CloseWindowHandler>,
}

impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        if cfg!(target_os = "macos") || cfg!(target_family = "wasm") {
            return div().id("window-controls");
        }

        // Windows 非客户区窗口控制依赖 `WM_NCLBUTTONDOWN`/`WM_NCLBUTTONUP` 保持 `propagate == true`，
        // 否则 `gpui_windows` 会把事件视作已被 UI 消费而跳过 `nc_button_pressed`（导致三键全部失效）。
        // 拖拽状态已收敛在同级的 `#bar` 上，这里不能拦截鼠标事件。
        let supported = window.window_controls();
        h_flex()
            .id("window-controls")
            .debug_selector(|| "window-controls".to_owned())
            .items_stretch()
            .flex_shrink_0()
            .h_full()
            .when(supported.minimize, |this| {
                this.child(WindowControlButton { kind: WindowControlKind::Minimize })
            })
            .when(supported.maximize, |this| {
                let kind = if window.is_maximized() {
                    WindowControlKind::Restore
                } else {
                    WindowControlKind::Maximize
                };
                this.child(WindowControlButton { kind })
            })
            .child(WindowControlButton { kind: WindowControlKind::Close(self.on_close_window) })
    }
}

pub(super) fn effective_title_bar_height(
    density: pebrel_settings::DensityName,
    native_layout: Option<TitleBarLayout>,
) -> f32 {
    native_layout.map_or_else(|| title_bar_height(density), |layout| layout.height)
}

/// Prepaint records the actual pane column before any titlebar paint runs. Keep
/// this cell for the workspace lifetime, so resizing and panel animations do not
/// allocate a new shared slot or duplicate the body's layout calculations.
#[derive(Clone)]
pub(super) struct WindowBackdrop {
    pane: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub(super) wallpaper: Entity<WorkspaceStrip>,
}

impl WindowBackdrop {
    pub(super) fn new(cx: &mut Context<NebulaWorkspace>) -> Self {
        let wallpaper = cx.new(WorkspaceStrip::new);
        cx.observe(&wallpaper, |_, _, cx| cx.notify()).detach();
        Self { pane: Rc::default(), wallpaper }
    }

    pub(super) fn record_pane(&self, bounds: Bounds<Pixels>) {
        self.pane.set(Some(bounds));
    }

    fn element(&self, top_tabs: bool) -> gpui::Canvas<()> {
        let pane_bounds = self.pane.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let card = crate::gpui_shell::theme::PaneCardStyle::current(cx);
                let shell = cx.theme().background;
                let tabs = crate::gpui_shell::theme::tab_bar_background(cx);
                if top_tabs && crate::gpui_shell::wallpaper::tab_bar_material_is_custom(cx) {
                    window.paint_quad(fill(bounds, tabs));
                    return;
                }
                let Some(pane) = pane_bounds.get() else {
                    window.paint_quad(fill(bounds, shell));
                    return;
                };
                let title_left = f32::from(bounds.origin.x);
                let title_right = title_left + f32::from(bounds.size.width);
                let pane_left = f32::from(pane.origin.x).clamp(title_left, title_right);
                let pane_right = f32::from(pane.right()).clamp(pane_left, title_right);
                let content = if card.radius == 0.0 {
                    crate::gpui_shell::theme::card_content_bg(cx)
                } else {
                    shell
                };

                // Adjacent bands receive alpha once. The actual pane bounds also
                // account for a hidden sidebar and an open file tree.
                for (left, right, color) in [
                    (title_left, pane_left, tabs),
                    (pane_left, pane_right, content),
                    (pane_right, title_right, shell),
                ] {
                    if right > left {
                        window.paint_quad(fill(
                            Bounds::new(
                                gpui::point(px(left), bounds.origin.y),
                                size(px(right - left), bounds.size.height),
                            ),
                            color,
                        ));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

/// Paint tab and file-tree seams after the terminal, including the titlebar span.
/// Both use the same pixel snapping and theme color; the right seam stays inside
/// the terminal edge so the subsequently painted drawer cannot cover it.
pub(super) fn paint_pane_dividers(
    bounds: Bounds<Pixels>,
    file_tree: bool,
    window: &mut Window,
    cx: &App,
) {
    let card = crate::gpui_shell::theme::PaneCardStyle::current(cx);
    let color = crate::gpui_shell::theme::card_divider_color(cx);
    if let Some(line) = pane_card_divider_bounds(bounds, card.divider, window.scale_factor()) {
        window.paint_quad(fill(line, color));
    }
    if file_tree {
        let mut edge = bounds;
        edge.origin.x += edge.size.width;
        if let Some(mut line) = pane_card_divider_bounds(edge, card.divider, window.scale_factor())
        {
            line.origin.x -= line.size.width;
            window.paint_quad(fill(line, color));
        }
    }
}

fn title_bar_frame() -> gpui::Div {
    div().relative().flex_shrink_0().on_mouse_down(MouseButton::Left, |_, _, cx| {
        // Window dragging owns this press; it must not anchor the document selection.
        gpui_component::global_state::GlobalState::suppress_text_selection(cx);
    })
}

/// 标题栏右侧工具组；右缘留白由平台层决定（见 `RIGHT_CONTROLS_INSET`）。
pub(super) fn title_bar_right_controls() -> gpui::Div {
    title_bar_panel_controls()
        .flex_shrink_0()
        .debug_selector(|| "titlebar-right-controls".into())
        .gap(px(TITLE_BAR_BUTTON_GAP))
        .pr(px(crate::platform::window_chrome::RIGHT_CONTROLS_INSET))
}

impl NebulaWorkspace {
    pub(super) fn render_terminal_find_button(
        &self,
        settings_active: bool,
        cx: &mut Context<Self>,
    ) -> gpui_component::button::Button {
        let language = crate::gpui_shell::config::ui_language(cx);
        let disabled = settings_active
            || self.tabs.get(self.active).and_then(WorkspaceTab::focused_view).is_none();
        toolbar_button("terminal-find", IconName::Search, disabled)
            .debug_selector(|| "terminal-find".to_owned())
            .aria_label(language.text(Message::TerminalReadingOpen))
            .tooltip(language.text(Message::TerminalReadingShortcut))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_workspace_palette_action(
                    WorkspacePaletteAction::TerminalReading { commands: false },
                    window,
                    cx,
                );
            }))
    }

    pub(super) fn render_window_title_bar(
        &self,
        settings_active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let top_tabs = self.tabs_position == pebrel_settings::TabsPositionName::Top;
        let native_layout = crate::platform::window_chrome::layout(window);
        let title_bar_height = effective_title_bar_height(self.density, native_layout);
        let align_with_native_controls =
            native_layout.is_some_and(|layout| layout.native_controls_visible);
        let left_inset = native_layout.map_or(12.0, |layout| layout.left_inset);
        // The component adds .pl_3() to the inner drag area in full screen.
        let fullscreen_inset =
            if window.is_fullscreen() { f32::from(window.rem_size()) * 0.75 } else { 0.0 };
        let bar = WorkspaceTitleBar::new()
            .on_close_window(cx.listener(|workspace, _, window, cx| {
                // Linux 的客户端标题栏默认直接销毁窗口；必须复用系统关窗的会话与文档守卫。
                if workspace.should_close_window(window, cx) {
                    window.remove_window();
                }
            }))
            .h(px(title_bar_height))
            .when(!settings_active, |bar| {
                // Explicit tab surfaces are painted once by TitleBarBackground.
                // Keep the pre-existing native-wallpaper path for inherited mode.
                let fill = if crate::gpui_shell::wallpaper::native_underlay_active(cx)
                    && !crate::gpui_shell::wallpaper::tab_bar_material_is_custom(cx)
                {
                    cx.theme().title_bar
                } else {
                    gpui::transparent_black()
                };
                bar.bg(fill).border_b_0()
            })
            .when(settings_active, |bar| bar.bg(gpui::transparent_black()).border_b_0())
            .when(top_tabs && native_layout.is_none(), |bar| {
                bar.pl(px(top_tabs::TOP_TAB_LEFT_INSET))
            })
            .when(top_tabs, |bar| {
                bar.child(self.render_top_title_bar(
                    settings_active,
                    align_with_native_controls,
                    window,
                    cx,
                ))
            })
            .when(!top_tabs, |bar| {
                bar.pl(px(left_inset)).child(self.render_sidebar_title_bar(
                    settings_active,
                    left_inset + fullscreen_inset,
                    window,
                    cx,
                ))
            });

        // AppKit owns both the control group and its geometry. Read the live
        // frames so system layout, resize and full-screen transitions agree.
        let bar =
            if let Some(layout) = native_layout { bar.pl(px(layout.left_inset)) } else { bar };

        title_bar_frame()
            .debug_selector(|| "workspace-titlebar".to_owned())
            .when(!settings_active, |title| title.child(self.window_backdrop.element(top_tabs)))
            .when(settings_active, |title| {
                let (sidebar_bg, content_bg) =
                    crate::gpui_shell::theme::settings_surface_colors(cx);
                let hairline = crate::gpui_shell::theme::settings_hairline(cx);
                title.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .child(
                            div()
                                .debug_selector(|| "settings-sidebar-titlebar".to_owned())
                                .w(px(SETTINGS_NAV_WIDTH))
                                .flex_shrink_0()
                                .bg(sidebar_bg),
                        )
                        .when(!cx.theme().is_dark(), |title| {
                            title.child(
                                div()
                                    .debug_selector(|| "settings-titlebar-divider".to_owned())
                                    .w(px(1.0))
                                    .flex_shrink_0()
                                    .bg(content_bg)
                                    .child(div().size_full().bg(hairline)),
                            )
                        })
                        .child(div().flex_1().min_w_0().bg(content_bg).when(!top_tabs, |title| {
                            title
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .child(
                                    crate::gpui_shell::config::ui_language(cx)
                                        .text(Message::CommonSettings),
                                )
                        })),
                )
            })
            .child(bar)
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, point};
    use gpui_component::{
        Root, WindowExt,
        text::{TextView, TextViewState},
    };

    #[gpui::test]
    fn terminal_find_precedes_command_manager_in_both_tab_layouts(cx: &mut TestAppContext) {
        use crate::gpui_shell::workspace::windowing;
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::scientific_render::init(cx);
            super::super::init(cx);
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        let mut workspace = None;
        let (_, window) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        window.simulate_resize(gpui::size(px(1200.0), px(800.0)));
        for mode in [gpui_component::ThemeMode::Dark, gpui_component::ThemeMode::Light] {
            for position in
                [pebrel_settings::TabsPositionName::Sidebar, pebrel_settings::TabsPositionName::Top]
            {
                for fullscreen in [false, true, false, true, false] {
                    window.update(|window, cx| {
                        if window.is_fullscreen() != fullscreen {
                            window.toggle_fullscreen();
                        }
                        gpui_component::Theme::change(mode, Some(window), cx);
                        workspace.update(cx, |workspace, cx| {
                            workspace.tabs_position = position;
                            cx.notify();
                        });
                        window.draw(cx).clear(cx);
                    });
                    // The app's controls must keep their row in full screen.
                    // TestWindow cannot verify the AppKit overlay's transparency.
                    let title = window.debug_bounds("workspace-titlebar").unwrap();
                    let find = window.debug_bounds("terminal-find").unwrap();
                    let commands = window.debug_bounds("command-manager-toggle").unwrap();
                    assert!(find.right() < commands.left(), "{position:?}, {fullscreen}");
                    assert!(find.top() >= title.top() && find.bottom() <= title.bottom());
                    assert!(commands.top() >= title.top() && commands.bottom() <= title.bottom());
                    let expected_height = if crate::platform::Platform::current()
                        == crate::platform::Platform::MacOS
                    {
                        52.0
                    } else {
                        48.0
                    };
                    assert_eq!(title.size.height, px(expected_height));
                    let controls = window.debug_bounds("titlebar-right-controls").unwrap();
                    let last_button = window.debug_bounds("toggle-right-sidebar").unwrap();
                    assert_eq!(
                        controls.right() - last_button.right(),
                        px(crate::platform::window_chrome::RIGHT_CONTROLS_INSET),
                        "{position:?}: toolbar actions keep their gap before the native controls"
                    );
                    let intra_step = px(TOOLBAR_BUTTON_SIZE + TITLE_BAR_BUTTON_GAP);
                    assert_eq!(find.size, gpui::size(px(TOOLBAR_BUTTON_SIZE), px(TOOLBAR_BUTTON_SIZE)));
                    assert_eq!(
                        commands.size,
                        gpui::size(px(TOOLBAR_BUTTON_SIZE), px(TOOLBAR_BUTTON_SIZE))
                    );
                    assert_eq!(
                        last_button.size,
                        gpui::size(px(TOOLBAR_BUTTON_SIZE), px(TOOLBAR_BUTTON_SIZE))
                    );
                    assert_eq!(commands.center().x - find.center().x, intra_step);
                    assert_eq!(last_button.center().x - commands.center().x, intra_step);
                    assert_eq!(find.center().y, last_button.center().y);

                    if crate::platform::Platform::current() != crate::platform::Platform::MacOS {
                        let min_btn = window.debug_bounds("window-control-minimize").unwrap();
                        let max_btn = window.debug_bounds("window-control-maximize").unwrap();
                        let close_btn = window.debug_bounds("window-control-close").unwrap();
                        for btn in [min_btn, max_btn, close_btn] {
                            assert_eq!(
                                btn.size,
                                gpui::size(px(WINDOW_CONTROL_WIDTH), title.size.height),
                                "{position:?}: window controls span full titlebar height"
                            );
                            assert_eq!(
                                btn.top(),
                                title.top(),
                                "{position:?}: window controls stay flush to the top edge"
                            );
                            assert_eq!(
                                btn.center().y,
                                last_button.center().y,
                                "{position:?}: window control icons align on the same vertical midline"
                            );
                        }
                        assert_eq!(
                            min_btn.left() - last_button.right(),
                            px(TITLE_BAR_GROUP_GAP),
                            "{position:?}: clear draggable gap separates tools from window controls"
                        );
                        assert_eq!(
                            max_btn.left(),
                            min_btn.right(),
                            "{position:?}: no dead-zone gap between minimize and maximize"
                        );
                        assert_eq!(
                            close_btn.left(),
                            max_btn.right(),
                            "{position:?}: no dead-zone gap between maximize and close"
                        );
                        assert_eq!(
                            close_btn.right(),
                            title.right(),
                            "{position:?}: close button reaches the top-right corner for Fitts's Law"
                        );
                        assert!(
                            min_btn.center().x - last_button.center().x
                                > max_btn.center().x - min_btn.center().x,
                            "{position:?}: inter-group center distance exceeds intra-group step"
                        );
                    }
                }
            }
        }
    }

    struct DocumentWindow(Entity<TextViewState>);

    impl Render for DocumentWindow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            v_flex()
                .size_full()
                .child(title_bar_frame().child(WorkspaceTitleBar::new().h(px(48.0))))
                .child(
                div()
                    .debug_selector(|| "titlebar-selection-document".to_owned())
                    .child(TextView::new(&self.0).selectable(true)),
            )
        }
    }

    #[gpui::test]
    fn title_bar_drag_does_not_anchor_document_selection(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let text = cx.new(|cx| TextViewState::markdown("Document text remains selectable", cx));
            let view = cx.new(|_| DocumentWindow(text));
            Root::new(view, window, cx)
        });
        let text = cx.debug_bounds("titlebar-selection-document").unwrap();
        cx.simulate_mouse_down(point(px(140.0), px(24.0)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(text.center(), Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_move(text.center(), None, Modifiers::default());
        assert!(cx.update(|window, cx| window.selected_text(cx).is_empty()));

        // The same reader must still support ordinary text dragging afterwards.
        let start = point(text.left() + px(1.0), text.top() + px(10.0));
        let end = point(start.x + px(80.0), start.y);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert!(!cx.update(|window, cx| window.selected_text(cx).is_empty()));
    }

    #[cfg(target_os = "windows")]
    #[gpui::test]
    fn windows_window_controls_propagate_nonclient_clicks(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let text = cx.new(|cx| TextViewState::markdown("Window control propagation", cx));
            let view = cx.new(|_| DocumentWindow(text));
            Root::new(view, window, cx)
        });
        cx.simulate_resize(gpui::size(px(800.0), px(400.0)));
        cx.refresh().unwrap();

        for selector in [
            "window-control-minimize",
            "window-control-maximize",
            "window-control-close",
        ] {
            let bounds = cx.debug_bounds(selector).unwrap();
            let pos = bounds.center();
            let down = cx.update(|window, cx| {
                window.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: MouseButton::Left,
                        position: pos,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                )
            });
            let up = cx.update(|window, cx| {
                window.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: MouseButton::Left,
                        position: pos,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    }),
                    cx,
                )
            });
            assert!(
                down.propagate,
                "{selector}: MouseDown must keep propagate=true so Windows records nc_button_pressed"
            );
            assert!(
                up.propagate,
                "{selector}: MouseUp must keep propagate=true so Windows completes HTMIN/HTMAX/HTCLOSE"
            );
        }
    }
}

#[cfg(test)]
mod density_tests {
    use super::{TitleBarLayout, effective_title_bar_height, title_bar_height};
    use pebrel_settings::DensityName;

    #[test]
    fn content_density_preserves_title_bar_height_and_native_layout() {
        assert_eq!(title_bar_height(DensityName::Standard), 48.0);
        assert_eq!(title_bar_height(DensityName::Compact), 48.0);
        assert_eq!(effective_title_bar_height(DensityName::Standard, None), 48.0);
        assert_eq!(effective_title_bar_height(DensityName::Compact, None), 48.0);
        let native =
            TitleBarLayout { height: 34.0, left_inset: 7.0, native_controls_visible: true };
        assert_eq!(effective_title_bar_height(DensityName::Compact, Some(native)), 34.0);
        assert!(title_bar_height(DensityName::Compact) >= 32.0 + 2.0 * 4.0);
    }
}
