use super::sidebar_groups::SidebarTabRow;
use super::*;
use crate::gpui_shell::widgets::toolbar_button;
use crate::i18n::Message;

/// 折叠箭头的固定布局槽。图标是 SVG，不应借任一字体的 advance 决定留白。
const TABS_DISCLOSURE_SLOT_W: f32 = 24.0;

/// 状态图形与 hover 关闭按钮共用的方形槽，中心不随图形宽度改变。
const TAB_STATUS_ICON_SIDE: f32 = 24.0;

/// 侧栏新建入口的生产命中区；鼠标测试直接复用，避免只验证一个近似按钮。
pub(super) fn sidebar_new_tab_control(
    header_group: SharedString,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id("sidebar-new-tab")
        .size(px(SIDEBAR_PLUS_SIZE))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .invisible()
        .group_hover(header_group, |button| button.visible())
        // 标题整行也可点击折叠；必须在按下阶段截断，不能等 Click
        // 才处理，否则父行已经收到同一次起手。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_click)
}

/// 事件 vs 状态：一个 tab 此刻该显示哪个静息徽章。
///
/// - `Done` 是**事件**——「回合完成了，你不在场」。你正看着这个 tab 时它没有
///   信息量了，还画一个点等于让用户去点掉自己刚亲眼看完的事，所以当前 tab
///   一律降回 `Idle`。
/// - 后台响铃补位到 `Done` 同理，只对非当前 tab 成立。`has_bell` 本身激活即清
///   （见 `TabMeta::has_bell`），这里再挡一次是因为清除发生在激活事件里，同一帧
///   内读到的可能还是旧值。
/// - 其余都是**状态**（转圈、等输入、等授权、失败），描述「此刻仍然如此」，你看
///   不看它都还成立，所以当前 tab 也照画。响铃补位的 `Idle` 前提保证了它不会
///   盖掉这些。
pub(super) fn resting_activity(
    activity: SidebarActivity,
    active: bool,
    has_bell: bool,
) -> SidebarActivity {
    match activity {
        SidebarActivity::Done | SidebarActivity::Completed if active => SidebarActivity::Idle,
        SidebarActivity::Idle if !active && has_bell => SidebarActivity::Done,
        other => other,
    }
}

impl NebulaWorkspace {
    pub(super) fn shell_status_label(
        tag: SharedString,
        family: SharedString,
        size_px: f32,
        color: gpui::Hsla,
    ) -> gpui::Div {
        // As in 1.7, short labels keep their intrinsic width and align right in
        // the status row. Only a long label is clipped to the available space.
        div()
            .max_w_full()
            .min_w_0()
            .truncate()
            .font_family(family)
            .text_size(px(size_px))
            .font_weight(FontWeight::NORMAL)
            .text_color(color)
            .child(tag)
    }

    pub(super) fn tab_status_slot(width: f32) -> gpui::Div {
        div().relative().w(px(width)).h_full().flex_shrink_0()
    }

    pub(super) fn tab_status_icon(icon: impl IntoElement) -> gpui::Div {
        h_flex()
            .size(px(TAB_STATUS_ICON_SIDE))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .child(icon)
    }

    /// Reserve the shaped shell label's width, capped to leave room for the title.
    pub(super) fn shell_status_width(
        window: &Window,
        tag: Option<&SharedString>,
        family: &SharedString,
        size_px: f32,
        minimum: f32,
        maximum: f32,
    ) -> f32 {
        let Some(tag) = tag else { return minimum };
        let line = window.text_system().shape_line(
            tag.clone(),
            px(size_px),
            &[gpui::TextRun {
                len: tag.len(),
                font: gpui::font(family.clone()),
                color: gpui::Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        f32::from(line.width).ceil().clamp(minimum, maximum.max(minimum))
    }

    /// 静态细轨道加 30% 的旋转弧。SVG 的缓存身份只含路径和像素尺寸，
    /// 每帧复用 alpha mask，仅更新矩阵；不重新生成路径或逐点混色。
    pub(super) fn spinner(
        phase: f32,
        track: gpui::Rgba,
        head: gpui::Rgba,
        workspace: gpui::WeakEntity<Self>,
    ) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                // 两处 status 容器的 hover 都用 invisible()：GPUI 的 Hidden
                // 分支跳过子元素 paint，根本不会走到这里。折叠/滚动则由
                // 当前 content mask 裁定；不要改成仍会调用 paint 的 opacity(0)。
                if bounds.intersect(&window.content_mask().bounds).is_empty() {
                    return;
                }
                let _ = workspace.update(cx, |workspace, cx| {
                    workspace.spinner_visible.set(true);
                    workspace.arm_activity_spinner_frame(window, cx);
                });
                // SVG mask 按宽度等比栅格化；吸附后仍须保持物理像素正方形，
                // 否则 16×17 的边界会让实际 sprite 中心与旋转中心错开。
                let side = window.pixel_snap(bounds.size.width.min(bounds.size.height));
                let origin =
                    window.pixel_snap_point(bounds.center() - gpui::point(side / 2.0, side / 2.0));
                let bounds = Bounds::new(origin, size(side, side));
                let center = bounds.center();
                let scale = window.scale_factor();
                let transform = gpui::TransformationMatrix::unit()
                    .translate(center.scale(scale))
                    .rotate(gpui::radians(phase * std::f32::consts::TAU))
                    .translate(center.scale(-scale));
                for (path, matrix, color) in [
                    ("icons/nebula-spinner-track.svg", gpui::TransformationMatrix::unit(), track),
                    ("icons/nebula-spinner-arc.svg", transform, head),
                ] {
                    if let Err(error) =
                        window.paint_svg(bounds, path.into(), None, matrix, color.into(), cx)
                    {
                        log::warn!("cannot draw activity spinner: {error}");
                    }
                }
            },
        )
        .size(px(11.0))
    }

    /// 保留打包字体 U+F256 的开掌轮廓，用其墨迹边界居中。
    /// 原字形宽 866 units、advance 600；按文字排版会向右溢出且受基线影响。
    /// 等输入与授权/提问共用手掌，颜色继续表达严重度。
    pub(super) fn waiting_hand(size_px: f32, color: gpui::Hsla) -> impl IntoElement {
        gpui::svg()
            .path("icons/nebula-waiting-hand.svg")
            .size(px(size_px))
            .flex_shrink_0()
            .text_color(color)
    }

    fn render_sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row_height = tab_scroll::tab_row_height(self.density);
        let row_pitch = self.tab_row_pitch();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // 数量 chip 数字：旧壳独用 ink_faint（比 ink_dim 再暗一档），chip 背
        // 景 surface 洗色不变——数字不该和标题抢层级。
        let faint = crate::gpui_shell::theme::faint_ink(cx);
        let active_bg = theme.sidebar_accent;
        let active_fg = theme.sidebar_accent_foreground;
        let glass = crate::gpui_shell::theme::selection_glass(cx);
        let hover_bg = theme.list_hover;
        let dark = theme.is_dark();
        // 标题走 UI sans，路径/状态短标才用 Normal 等宽；有图标时才占图标槽。
        let settings = cx.try_global::<crate::gpui_shell::config::Settings>();
        let tab_close_visible = settings.map(|settings| settings.tab_close_visible).unwrap_or(true);
        let tab_reveal = settings
            .map(|settings| settings.tab_reveal)
            .unwrap_or(pebrel_settings::TabRevealName::Slide);
        let chrome_family = theme.font_family.clone();
        let metadata_family = theme.mono_font_family.clone();
        let symbol_family: SharedString = crate::font_install::SYMBOL_FONT_FAMILY.into();
        // 界面字号独立于终端缩放。
        let label_px = settings.map(|settings| settings.ui_font_size_px).unwrap_or(15.0);

        let ui_scale = f32::from(theme.font_size) / 14.0;
        let rows = self.sidebar_tab_rows(cx);
        let language = crate::gpui_shell::config::ui_language(cx);
        // 受约束拖拽的渲染参数：激活后被拖行骑指针位移，落点槽位由位移换算。
        let drag = self
            .tab_drag
            .as_ref()
            .filter(|d| d.active && d.axis == TabDragAxis::Vertical)
            .and_then(|d| {
                let target = Self::sidebar_drag_slot(d, &rows);
                Some((rows.index_of(d.source)?, rows.index_of(target)?, d.offset))
            });

        let (tabs_scroll, tabs_show) = self.tabs_visible_window(rows.len());
        // 行的确定宽度：侧栏宽 − 侧栏 p_2 两边 − 列表右侧滚动条留白。
        // 与下面 `label_avail` 同一份减法口径，两者不能各算一套。
        let sidebar_w = self.effective_sidebar_width(window);
        let row_w = (sidebar_w - 16.0 - tab_scroll::TAB_SCROLL_GUTTER).max(1.0);
        let items = (tabs_scroll..tabs_scroll + tabs_show)
            .filter_map(|slot| rows.row(slot).map(|item| (slot, item)))
            .map(|(slot, item)| {
                let ix = match item {
                    SidebarTabRow::Tab(ix) => ix,
                    SidebarTabRow::Group { group, count, collapsed } => {
                        let label = group.label(language);
                        let title = group.directory_path().unwrap_or_else(|| label.clone());
                        let group_hover: SharedString = format!("sidebar-group-hover-{slot}").into();
                        let line = || div().flex_1().min_w(px(12.0)).h(px(1.0)).bg(theme.border)
                            .group_hover(group_hover.clone(), |line| line.bg(muted));
                        return Button::new(("sidebar-tab-group", slot))
                            .debug_selector(move || format!("sidebar-tab-group-{slot}"))
                            .group(group_hover.clone())
                            .text()
                            .w(px(row_w))
                            .h(px(row_height))
                            .px_0()
                            .cursor_pointer()
                            .aria_label(label.clone())
                            .tooltip(title)
                            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                this.toggle_sidebar_tab_group(group.clone(), event.modifiers().alt, cx);
                            }))
                            .child(h_flex().w_full().px_2().gap_2().items_center()
                                .child(line())
                                .child(h_flex().id("sidebar-group-label").min_w_0().gap(px(6.0))
                                    .text_color(muted)
                                    .group_hover(group_hover.clone(), |label| label.text_color(active_fg))
                                    .child(Icon::new(if collapsed { IconName::ChevronRight } else { IconName::ChevronDown })
                                        .size(px(10.0)).flex_shrink_0())
                                    .child(div().max_w(px(row_w * 0.50)).truncate()
                                        .font_family(chrome_family.clone())
                                        .text_size(px(10.5 * ui_scale)).font_weight(FontWeight::SEMIBOLD)
                                        .child(label))
                                    .child(div().font_family(metadata_family.clone())
                                        .text_size(px(10.5 * ui_scale)).text_color(faint)
                                        .child(count.to_string())))
                                .child(line()))
                            .into_any_element();
                    },
                    SidebarTabRow::Divider => {
                        return h_flex()
                            .id(("sidebar-tab-divider", slot))
                            .debug_selector(move || format!("sidebar-tab-divider-{slot}"))
                            .w(px(row_w)).h(px(row_height)).px_2().gap_2().items_center()
                            .child(div().flex_1().h(px(1.0)).bg(theme.border))
                            .child(div().font_family(chrome_family.clone())
                                .text_size(px(10.5 * ui_scale)).font_weight(FontWeight::SEMIBOLD)
                                .text_color(faint).child(language.text(Message::ChromeTabGroupingDividerLabel)))
                            .child(div().flex_1().h(px(1.0)).bg(theme.border))
                            .into_any_element();
                    },
                };
                let active = ix == self.active;
                let TabPresentation {
                    title,
                    tooltip,
                    is_settings,
                    activity,
                    logo_image,
                    logo_pending,
                    program_glyph,
                    shell_tag,
                    color: tab_color,
                    renaming,
                    pane_count,
                    local_administrator,
                } = self.tab_presentation(ix, cx, dark);
                let hover_group: SharedString = format!("sidebar-tab-hover-{ix}").into();
                let has_program_glyph = program_glyph.is_some();
                let status_width = Self::shell_status_width(
                    window,
                    shell_tag.as_ref(),
                    &metadata_family,
                    label_px * SIDEBAR_TAG_SCALE,
                    TAB_STATUS_SLOT_W,
                    row_w * 0.45,
                );
                let cross_window_drag = self.cross_window_drag_payload(ix, cx);
                // 用户明确设置过的标签色：行左侧一条竖光条（上下各留 7、宽 2.5，
                // 与旧壳 strip 同源）。默认标签不占这层视觉层级。
                //
                // 光条贴住行左缘，不沿用旧壳的左内缩 4：旧壳内容起点是 14px，这里
                // 是 `px_2` = 0.5rem，rem 跟随界面字号（默认 14 → 7px，最小 10 →
                // 5px）。内缩会让光条贴上图标；贴边时间隙就是内边距减光条宽，随
                // 字号一起缩放。
                let strip = tab_color.map(|color| gpui::Rgba {
                    r: color.r as f32 / 255.0,
                    g: color.g as f32 / 255.0,
                    b: color.b as f32 / 255.0,
                    a: 1.0,
                });
                let status_color = if active { active_fg } else { muted };
                let resting_status: Option<gpui::AnyElement> = match activity {
                    SidebarActivity::Running => {
                        let (track, head) =
                            crate::gpui_shell::theme::sidebar_spinner_colors(cx, active);
                        Some(Self::spinner(self.spinner_phase, track, head, cx.weak_entity()).into_any_element())
                    },
                    SidebarActivity::Paused => Some(
                        Icon::new(IconName::Pause)
                            .xsmall()
                            .text_color(theme.warning)
                            .into_any_element(),
                    ),
                    // 回合完成、等下一条指令：旧壳蓝点语义——不转圈，留一个
                    // 「有结果没看」的痕迹。
                    SidebarActivity::Done => Some(
                        div().size(px(6.0)).rounded_full().bg(theme.primary).into_any_element(),
                    ),
                    // 刚完成：先闪一个对勾做确认，`COMPLETION_FLASH` 之后沉降
                    // 成上面那个圆点（同一件事的两个阶段，不是两种语义）。
                    SidebarActivity::Completed => Some(
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(theme.success)
                            .into_any_element(),
                    ),
                    // 上一条命令非 0 退出：⚠ 三角就是给失败的，形状本身在所有
                    // 终端/编辑器里都这么读。pane 级故障用下面的 ✕，两者不同。
                    SidebarActivity::CommandFailed => Some(
                        Icon::new(IconName::TriangleAlert)
                            .xsmall()
                            .text_color(theme.danger)
                            .into_any_element(),
                    ),
                    // 停在 [y/n]/口令/Press ENTER 上：也要你动手，但这是常态，
                    // 用 Attention 的警示形状去喊会把真正要紧的那个喊废。
                    SidebarActivity::WaitingInput => Some(
                        Self::waiting_hand(label_px, theme.primary)
                            .into_any_element(),
                    ),
                    // 停在授权/提问上：同样是「有人在等你」，所以跟
                    // `WaitingInput` 用同一个手掌——形状表达语义。差别走颜色轴：
                    // 它会把整个回合卡住，值得 warning。⚠ 三角留给失败，拿它表
                    // 示「问你一句」会跟所有终端/编辑器的既有读法冲突。
                    SidebarActivity::Attention => Some(
                        Self::waiting_hand(label_px, theme.warning)
                            .into_any_element(),
                    ),
                    SidebarActivity::Failed => Some(
                        Icon::new(IconName::CircleX)
                            .xsmall()
                            .text_color(theme.danger)
                            .into_any_element(),
                    ),
                    SidebarActivity::Idle => shell_tag.map(|tag| {
                        Self::shell_status_label(
                            tag,
                            metadata_family.clone(),
                            label_px * SIDEBAR_TAG_SCALE,
                            status_color,
                        )
                        .into_any_element()
                    }),
                };
                // 三类行位移（旧壳 tab_drag_draw_y 的语义）：被拖行骑指针，
                // 源与落点之间的行向反方向让一个槽位，其余不动。存储顺序在
                // 拖拽期间不变，释放时一次性提交。
                let (dragged, shift) = match drag {
                    Some((src, _, _)) if slot == src => (true, 0.0),
                    Some((src, tgt, _)) if src < tgt && slot > src && slot <= tgt => {
                        (false, -row_pitch)
                    },
                    Some((src, tgt, _)) if src > tgt && slot >= tgt && slot < src => {
                        (false, row_pitch)
                    },
                    _ => (false, 0.0),
                };
                let row = h_flex()
                .id(("sidebar-tab", ix))
                .debug_selector(move || format!("sidebar-tab-{ix}"))
                .when_some(tooltip, |row, text| row.tooltip(move |window, cx| {
                    tab_presentation::tooltip(text.clone(), window, cx)
                }))
                .group(hover_group.clone())
                .relative()
                // 旧壳 `layout.tabs[i]` 的命中矩形覆盖整条可见行。
                //
                // 这里必须是**显式像素宽**，不能用 `w_full`：行在
                // `tab_scroll::wrap_tabs_scroll_list` 的 overflow_hidden 容器
                // 里，百分比宽度到不了这一层，会回落成 shrink-to-fit——表现
                // 就是行宽跟着文件名长短变，带图标的行还整体右移一个图标宽
                // （用户 08-19 报的侧栏 tab 宽度乱跳）。双击重命名"看起来正常"
                // 只是因为 Input 恰好把容器撑满，不是宽度真的对了。
                .w(px(row_w))
                // 内容再宽也不许把行撑开：截断后的标题若比测量值宽一两像素，
                // 撑开的行会重新引入上面那个症状。
                .overflow_hidden()
                .gap_2()
                .px_2()
                .h(px(row_height))
                .items_center()
                // 旧壳 pill 圆角 = UI_CORNER_RADIUS_LOGICAL(8)，rounded_md(6)
                // 偏小一圈，选中水洗的轮廓形状会不一样。
                .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
                // GPUI 默认文本样式可能把侧栏整行带到中等/粗体；旧壳
                // tab chrome 使用终端 Regular face，所有子文本从这里继承常规字重。
                .font_weight(FontWeight::NORMAL)
                .cursor_pointer()
                .when(active, |item| {
                    let item = item.text_color(active_fg);
                    if let Some(glass) = glass { glass.apply(item) } else { item.bg(active_bg) }
                })
                .when(!active && !dragged, |item| {
                    item.text_color(muted).hover(|style| style.bg(hover_bg))
                })
                .when(!active && dragged, |item| item.text_color(muted).bg(hover_bg))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(ix, window, cx);
                }))
                // 受约束拖拽：按下待命（源下标 + 按点 Y），移动阈值与让位
                // 由 update_tab_drag 驱动；激活后的指针独占见 render 根部
                // 的透明罩层。
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.tab_drag = Some(TabDrag {
                            source: ix,
                            cross_window: this.cross_window_drag_payload(ix, cx),
                            cross_window_target: None,
                            press_x: f32::from(event.position.x),
                            press_y: f32::from(event.position.y),
                            axis: TabDragAxis::Vertical,
                            pitch: row_pitch,
                            offset: 0.0,
                            active: false,
                            force_tear_out: false,
                            dock: None,
                        });
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.request_close_tab(ix, window, cx);
                    }),
                )
                .on_double_click(cx.listener(move |this, _, window, cx| {
                    // 旧壳 `ChromeHit::Tab` + DoubleClick → BeginRename。
                    cx.stop_propagation();
                    this.begin_rename(ix, window, cx);
                }))
                .when_some(strip, |row, color| {
                    row.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(7.0))
                            .w(px(2.5))
                            .h(px(row_height - 14.0))
                            .rounded_full()
                            .bg(color),
                    )
                })
                // 权限属于整个会话，先于程序身份呈现，且不被 AI 图标替换。
                .when(local_administrator, |row| {
                    row.child(tab_presentation::administrator_badge(
                        format!("sidebar-admin-{ix}").into(),
                        cx,
                    ))
                })
                // 行首图标的优先级：**先身份、后形态**。AI 品牌图 / 程序字位
                // 表达「这个 tab 里在跑什么」，它必须跟随聚焦 pane；2×2
                // 分屏标记只在没有身份可显示时补位。
                // 反过来（分屏就一律画 grid）会让 claude 分屏之后标签上再也
                // 看不出跑着 claude——用户 08-23 报的「侧边 tab 不跟随激活
                // tab 变化」就是这个。数量由尾部胶囊表达，不必和图标抢槽位。
                .when(is_settings, |row| {
                    row.child(
                        div().w(px(TAB_LABEL_ICON_W)).flex_shrink_0().flex().justify_center().child(
                            Icon::new(IconName::Settings)
                                .small()
                                .text_color(if active { active_fg } else { muted }),
                        ),
                    )
                })
                .when_some(logo_image.clone(), |row, image| {
                    row.child(
                        div().w(px(TAB_LABEL_ICON_W)).flex_shrink_0().flex().items_center().justify_center().child(
                            // 共用原图和 GPU 灰度处理；hover 只切绘制层，不重解码或改变占位。
                            div()
                                .relative()
                                .size(px(TAB_LABEL_ICON_SIZE))
                                .child(
                                    img(image.clone())
                                        .id(("sidebar-logo-idle", ix))
                                        .size_full()
                                        .object_fit(ObjectFit::Contain)
                                        .when(!active, |icon| {
                                            icon.grayscale(true).opacity(0.85)
                                                .group_hover(hover_group.clone(), |style| style.invisible())
                                        }),
                                )
                                .when(!active, |slot| {
                                    slot.child(
                                        img(image)
                                            .id(("sidebar-logo-hover", ix))
                                            .absolute()
                                            .inset_0()
                                            .size_full()
                                            .object_fit(ObjectFit::Contain)
                                            .invisible()
                                            .group_hover(hover_group.clone(), |style| style.visible()),
                                    )
                                }),
                        ),
                    )
                })
                .when_some(program_glyph, |row, glyph| {
                    row.child(
                        div()
                            .id(("sidebar-program-icon", ix))
                            .w(px(if logo_pending { TAB_LABEL_ICON_SIZE } else { TAB_LABEL_ICON_W }))
                            .flex_shrink_0()
                            .font_family(symbol_family.clone())
                            .text_size(px(label_px))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(if active { active_fg } else { muted })
                            .group_hover(hover_group.clone(), |style| style.text_color(active_fg))
                            .child(crate::gpui_shell::widgets::terminal_glyph(glyph, TAB_LABEL_ICON_SIZE)),
                    )
                })
                .when(
                    pane_count > 1 && !is_settings && logo_image.is_none() && !has_program_glyph,
                    |row| {
                        row.child(
                            div()
                                .w(px(TAB_LABEL_ICON_W))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(pane_header::split_glyph(
                                    label_px * 0.78,
                                    if active { active_fg } else { muted },
                                )),
                        )
                    },
                )
                // GPUI truncates the actual shaped title within its flex column.
                .child(match renaming {
                    Some(input) => div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                cx.stop_propagation();
                                this.cancel_rename(window, cx);
                            }
                        }))
                        .child(
                            Input::new(&input)
                                .w_full()
                                .text_size(px(label_px))
                                .font_family(chrome_family.clone()),
                        )
                        .into_any_element(),
                    None => div()
                        .flex_1()
                        .min_w_0()
                        .font_family(chrome_family.clone())
                        .text_size(px(label_px))
                        .font_weight(FontWeight::NORMAL)
                        .truncate()
                        .child(title)
                        .into_any_element(),
                })
                .when(pane_count > 1, |row| {
                    row.child(
                        div()
                            .id(("sidebar-pane-count", ix))
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .hover(|style| style.bg(theme.muted.opacity(0.5)))
                            .active(|style| style.bg(theme.muted))
                            .flex_shrink_0()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.cycle_pane_focus(ix, window, cx);
                            }))
                            .child(pane_header::split_layout_icon(
                                &self.tabs[ix],
                                label_px,
                                if active { active_fg } else { muted },
                            )),
                    )
                })
                .child(
                    Self::tab_status_slot(status_width)
                        .when_some(resting_status, |slot, status| {
                            slot.child(
                                h_flex()
                                    .absolute()
                                    .inset_0()
                                    .justify_end()
                                    .items_center()
                                    .group_hover(hover_group.clone(), |item| item.invisible())
                                    .child(if matches!(activity, SidebarActivity::Idle) {
                                        status
                                    } else {
                                        Self::tab_status_icon(status).into_any_element()
                                    }),
                            )
                        })
                        .child(
                            // 关闭按钮跟状态徽章共用同一个居中槽位：位置由
                            // flex 给出，不再硬写 top 偏移。
                            h_flex()
                                .absolute()
                                .inset_0()
                                .justify_end()
                                .items_center()
                                .invisible()
                                .group_hover(hover_group, |slot| slot.visible())
                                .when(tab_close_visible, |slot| {
                                        slot.child(Self::tab_status_icon(
                                            Button::new(("close-tab", ix))
                                                .icon(IconName::Close)
                                                .ghost()
                                                .xsmall()
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.request_close_tab(ix, window, cx);
                                                    },
                                                )),
                                        ))
                                    }),
                        ),
                )
                // 右键只记锚点：菜单由 workspace 根上唯一一份宿主画。挂
                // `.context_menu()` 会让每个标签行都渲染同一个 PopupMenu，
                // 阴影按标签数叠厚（见 `tab_menu.rs` 模块头）。
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_tab_context_menu(ix, event.position, window, cx);
                    }),
                )
                .when_some(cross_window_drag, |row, payload| {
                    row.on_drag(payload, |payload, _, _, cx| {
                        NebulaWorkspace::cross_window_drag_preview(payload, cx)
                    })
                });
                if dragged {
                    // 骑指针 + 提到最上层画（deferred 只延后绘制、不动布局），
                    // 阴影给"拿起来"的抬升感。
                    gpui::deferred(
                        row.top(px(drag.map(|(_, _, off)| off).unwrap_or(0.0))).shadow_md(),
                    )
                    .into_any_element()
                } else if shift != 0.0 {
                    // 让位滑动：进位方向 ease-out 滑入（旧壳是双向弹簧；回位
                    // 这里先直落，违和再补逐帧插值）。设置「标签动画=立即」时
                    // 直接落位（旧壳 TabRevealMotion::Instant 的 Snap 语义）。
                    if tab_reveal == pebrel_settings::TabRevealName::Instant {
                        row.top(px(shift)).into_any_element()
                    } else {
                        row.with_animation(
                            ("tab-make-way", ix),
                            Animation::new(Duration::from_millis(120))
                                .with_easing(ease_out_quint()),
                            move |row, t| row.top(px(shift * t)),
                        )
                        .into_any_element()
                    }
                } else {
                    row.into_any_element()
                }
            })
            .collect::<Vec<_>>();

        let header_group: SharedString = "sidebar-tabs-header-hover".into();
        let count: SharedString = self.tabs.len().to_string().into();

        let sidebar = v_flex()
            .w(px(sidebar_w))
            .h_full()
            .flex_shrink_0()
            // workspace 根保持透明，侧栏自己只铺一层壳色；否则终端卡会
            // 叠到根底色上，把 Acrylic 的目标透明度二次增浓。
            .bg(crate::gpui_shell::theme::tab_bar_background(cx))
            // 上边距为零：侧栏 / 终端卡 / 右侧抽屉三列顶边一律贴 chrome 下沿
            // （用户 08-26 裁定「左侧 tab 抬到和文件树顶部一致」）。左右和底部
            // 仍是旧壳的 8px。
            .px_2()
            .pb_2()
            .gap(px(tab_scroll::tab_row_gap(self.density)))
            // 待命阶段（未过阈值）的指针跟踪；激活后由根部罩层独占接管。
            .on_mouse_move(cx.listener(|this, event, window, cx| {
                this.update_tab_drag(event, window, cx);
            }))
            .child(
                h_flex()
                    .id("sidebar-tabs-toggle")
                    .debug_selector(|| "sidebar-tabs-toggle".into())
                    .group(header_group.clone())
                    .w_full()
                    .h(px(row_height))
                    .pb_1()
                    // 旧壳标题文字从 panel_x + 16px 起；侧栏根已有 8px
                    // padding，这里再补 8px，箭头不会贴住左边缘。
                    .pl_2()
                    .items_center()
                    .cursor_pointer()
                    // `ChromeHit::TabsSection` 命中整条 tabs_header。监听必须
                    // 挂在标题行根节点，右侧空白区同样可以折叠，而不是只有
                    // 箭头、标题和数量这一小段能点。
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_tabs_section(cx);
                    }))
                    .child(
                        // 箭头、TABS 和计数仍作为一个排版段；折叠命中已经
                        // 提升到外层整行。右侧 +/⋯ 自己停止冒泡。
                        h_flex()
                            .h_full()
                            .items_center()
                            .font_family(chrome_family.clone())
                            .pr_1()
                            .child(
                                // 折叠三角用组件库线性 Chevron（lucide 细线），
                                // 不再用 Nerd Font 实心字位——后者在侧栏标题
                                // 上偏重、和右侧 +/⋯ 的 SVG 不一套语言。
                                h_flex()
                                    .w(px(TABS_DISCLOSURE_SLOT_W))
                                    .h_full()
                                    .flex_shrink_0()
                                    .items_center()
                                    .child(
                                        Icon::new(if self.tabs_section_collapsed {
                                            IconName::ChevronRight
                                        } else {
                                            IconName::ChevronDown
                                        })
                                        .xsmall()
                                        .text_color(muted),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(label_px * SIDEBAR_TITLE_SCALE))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(muted)
                                    .child("TABS"),
                            )
                            .child(
                                // chip 尺寸贴旧壳公式：h = max(cell_h×0.82×1.18, 11)
                                // ≈ 18-19px（不是 22），1 位数宽 max(adv+8, h×1.25)。
                                // 数字 ink_faint。
                                h_flex()
                                    .ml_2()
                                    .h(px((label_px * 1.22 * SIDEBAR_TITLE_SCALE * 1.18).max(11.0)))
                                    .min_w(px(label_px * 0.62 + 8.0))
                                    .px_2()
                                    .justify_center()
                                    .items_center()
                                    .rounded_full()
                                    .bg(theme.muted)
                                    .text_size(px(label_px * SIDEBAR_TITLE_SCALE))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(faint)
                                    .child(count),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                // 旧壳 `ChromeHit::NewTab`：直接开设置里的默认
                                // shell，不经过选择器。三点才是 NewTabMenu。
                                sidebar_new_tab_control(
                                    header_group.clone(),
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.add_terminal(window, cx);
                                    }),
                                )
                                    .rounded_md()
                                    .text_color(muted)
                                    .hover(|button| button.bg(hover_bg).text_color(theme.foreground))
                                    .tooltip(|window, cx| {
                                        gpui_component::tooltip::Tooltip::new(
                                            crate::gpui_shell::config::ui_language(cx)
                                                .text(crate::i18n::Message::ChromeNewTerminalCtrlShiftT),
                                        )
                                        .build(window, cx)
                                    })
                                    .child(
                                        Icon::new(IconName::Plus).with_size(px(SIDEBAR_HEADER_ICON)),
                                    ),
                            )
                            .child(self.sidebar_group_control(header_group, cx))
                            .child(
                                h_flex()
                                    .id("sidebar-tabs-menu")
                                    .w(px(SIDEBAR_MENU_W))
                                    .h(px(SIDEBAR_PLUS_SIZE))
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_color(muted)
                                    .hover(|button| button.bg(hover_bg).text_color(theme.foreground))
                                    .tooltip(|window, cx| {
                                        gpui_component::tooltip::Tooltip::new(
                                            crate::gpui_shell::config::ui_language(cx)
                                                .text(crate::i18n::Message::ChromeNewTerminalCtrlK),
                                        )
                                            .build(window, cx)
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_shell_palette(window, cx);
                                    }))
                                    .child(
                                        Icon::new(IconName::EllipsisVertical)
                                            .with_size(px(SIDEBAR_HEADER_ICON)),
                                    ),
                            ),
                    ),
            )
            .child(self.render_tabs_section(items, rows.len(), cx));
        sidebar
    }

    /// 与旧壳 `nebula_tabs_section_open` 同义：点标题整行折叠/展开。
    /// 卷帘只裁剪槽位，视口高度在动画期间冻结，避免量到裁剪高后把溢出
    /// 列表锁成一行滚动区。
    fn toggle_tabs_section(&mut self, cx: &mut Context<Self>) {
        self.tabs_section_collapsed = !self.tabs_section_collapsed;
        // 卷帘一动，菜单锚定的那一行就不在原处了。
        self.tab_menu = None;
        self.tabs_fold_armed = true;
        self.tabs_fold_seq = self.tabs_fold_seq.wrapping_add(1).max(1);
        let seq = self.tabs_fold_seq;
        self.tabs_fold_frozen = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let _ = this.update(cx, |this, cx| {
                if this.tabs_fold_seq == seq {
                    this.tabs_fold_frozen = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Tab 列表槽位。展开时列表是侧栏 `v_flex` 的 `flex_1` 子项，视口等于
    /// 面板剩余高度（旧壳 `tabs_avail`）。折叠动画只按**上次量到的剩余
    /// 高度**卷帘，绝不按全部行高，也不把裁剪高度写回窗口。
    fn render_tabs_section<I>(
        &self,
        items: I,
        row_count: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement
    where
        I: IntoIterator,
        I::Item: IntoElement,
    {
        let collapsed = self.tabs_section_collapsed;
        let list = self.wrap_tabs_scroll_list(
            items.into_iter().map(|item| item.into_any_element()),
            row_count,
            cx,
        );
        if collapsed && !self.tabs_fold_frozen {
            return div().into_any_element();
        }
        if !self.tabs_fold_armed || !self.tabs_fold_frozen {
            return if collapsed { div().into_any_element() } else { list };
        }
        let slot_h = self.tabs_viewport_h;
        let (from, to) = if collapsed { (slot_h, 0.0) } else { (0.0, slot_h) };
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(list)
            .with_animation(
                ("tabs-fold", collapsed as usize),
                Animation::new(Duration::from_millis(240)).with_easing(ease_out_quint()),
                move |slot, t| {
                    let height = from + (to - from) * t;
                    if !collapsed && t >= 1.0 { slot } else { slot.max_h(px(height)) }
                },
            )
            .into_any_element()
    }

    /// 侧栏槽位：宽度在 0..持久化宽度间以 ease-out 滑动，近似旧壳
    /// response=0.14 的 swift-out 弹簧；内容保持固定宽、由槽位裁剪，
    /// 终端卡随 flex 布局自然滑移收编空间（对齐旧壳"卡骑在折叠动画上"
    /// 的观感）。动画按方向换 key 重启，端点随运行时设置变化。
    pub(super) fn render_sidebar_slot(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let collapsed = self.sidebar_collapsed;
        if tab_reveal_instant(cx) || !self.sidebar_fold_armed {
            return if collapsed {
                div().into_any_element()
            } else {
                self.render_sidebar(window, cx).into_any_element()
            };
        }
        let width =
            self.sidebar_closing_width.unwrap_or_else(|| self.effective_sidebar_width(window));
        let (from, to) = if collapsed { (width, 0.0) } else { (0.0, width) };
        div()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .child(self.render_sidebar(window, cx))
            .with_animation(
                ("sidebar-fold", collapsed as usize),
                Animation::new(Duration::from_millis(240)).with_easing(ease_out_quint()),
                move |slot, t| slot.w(px(from + (to - from) * t)),
            )
            .into_any_element()
    }

    /// 侧栏模式的标题栏：左边侧栏开关 + 齿轮，右边共享详情侧栏，中间在侧栏
    /// 折叠时顶上活动 tab 的名字。与顶部 tab 模式的 [`Self::render_top_title_bar`]
    /// 对称——两种布局各自持有自己那条标题带的全部内容。
    pub(super) fn render_sidebar_title_bar(
        &self,
        settings_active: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        // 颜色先取出来：`cx.theme()` 不可变借着 cx，后面每个 `cx.listener`
        // 都要可变借，混在一个表达式里借用检查过不去。
        let secondary = cx.theme().secondary;
        let settings_accent = cx.theme().primary;
        let (settings_fill, settings_border) =
            if cx.theme().is_dark() { (0.16, 0.34) } else { (0.14, 0.30) };
        let sidebar_visible = !self.sidebar_collapsed && !self.reader_focus_active(cx);
        let language = crate::gpui_shell::config::ui_language(cx);
        let port_forward_button = self.render_port_forward_button(cx);
        let broadcast_button = self.render_toolbar_broadcast(cx);
        h_flex()
            .size_full()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    // Keep toolbar gaps independent of the UI font/rem size.
                    .gap(px(8.0))
                    .items_center()
                    .occlude()
                    .child(
                        toolbar_button("toggle-sidebar", IconName::PanelLeft, settings_active)
                            // 侧栏是开关而非一次性动作：展开期间必须持续显示
                            // 选中底，和旧壳 `left_sidebar_visible()` 同义。
                            .selected(sidebar_visible)
                            // Ghost 的全局 selected 使用 hover_strong，静态底比
                            // 旧壳亮一档；仅此按钮覆写回旧壳 surface。
                            .when(sidebar_visible, |button| button.bg(secondary))
                            .tooltip(language.text(Message::ChromeToggleSidebar))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.reader_focus_active(cx) {
                                    this.clear_reader_focus(cx);
                                } else {
                                    this.sidebar_collapsed = !this.sidebar_collapsed;
                                }
                                this.sidebar_fold_armed = !tab_reveal_instant(cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        toolbar_button("open-settings", IconName::Settings, false)
                            .debug_selector(|| "open-settings".into())
                            .rounded(px(6.0))
                            .toggled(settings_active)
                            .when(settings_active, |button| {
                                button
                                    .bg(settings_accent.opacity(settings_fill))
                                    .border_1()
                                    .border_color(settings_accent.opacity(settings_border))
                                    .text_color(settings_accent)
                            })
                            .tooltip(language.text(Message::ChromeSettingsShortcut))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_settings(window, cx);
                            })),
                    ),
            )
            .when(!settings_active, |row| row.child(self.render_active_pane_title(cx)))
            .when(settings_active, |row| row.child(div().flex_1()))
            .child(
                window_titlebar::title_bar_right_controls()
                    .when_some(broadcast_button, |controls, button| controls.child(button))
                    .child(self.render_terminal_find_button(settings_active, cx))
                    .child(
                        toolbar_button(
                            "toggle-command-manager",
                            Icon::new(Icon::empty())
                                .path(crate::gpui_shell::assets::nav::COMMAND_MANAGER),
                            false,
                        )
                        .debug_selector(|| "command-manager-toggle".into())
                        .selected(self.command_manager_open)
                        .tooltip(language.text(Message::ChromeCommandList))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_command_manager(window, cx);
                        })),
                    )
                    .when_some(port_forward_button, |controls, button| controls.child(button))
                    .child(self.render_right_sidebar_button(settings_active, cx)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gpui-test-support")]
    mod layout {
        use super::*;
        use std::cell::RefCell;
        use std::rc::Rc;

        struct StatusProbe {
            label: SharedString,
            font_size: f32,
            mask: Rc<RefCell<Option<Bounds<Pixels>>>>,
        }

        impl Render for StatusProbe {
            fn render(
                &mut self,
                _window: &mut Window,
                _cx: &mut Context<Self>,
            ) -> impl IntoElement {
                let mask = self.mask.clone();
                h_flex()
                    .id("status-probe-row")
                    .debug_selector(|| "status-probe-row".to_owned())
                    .w(px(200.0))
                    .h(px(tab_scroll::tab_row_height(pebrel_settings::DensityName::Standard)))
                    .px_2()
                    .overflow_hidden()
                    .child(div().flex_1())
                    .child(
                        NebulaWorkspace::tab_status_slot(TAB_STATUS_SLOT_W)
                            .id("status-probe-slot")
                            .debug_selector(|| "status-probe-slot".to_owned())
                            .child(
                                h_flex().absolute().inset_0().justify_end().items_center().child(
                                    NebulaWorkspace::shell_status_label(
                                        self.label.clone(),
                                        ".SystemUIFont".into(),
                                        self.font_size,
                                        gpui::black(),
                                    )
                                    .id("status-probe-label")
                                    .debug_selector(|| "status-probe-label".to_owned()),
                                ),
                            )
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |_, _, window, _| {
                                        *mask.borrow_mut() = Some(window.content_mask().bounds);
                                    },
                                )
                                .absolute()
                                .size_full(),
                            ),
                    )
            }
        }

        #[gpui::test]
        fn short_shells_align_right_long_shells_fit_and_glyph_ink_keeps_row_padding(
            cx: &mut gpui::TestAppContext,
        ) {
            cx.update(gpui_component::init);
            for font_size in [12.0, 15.0, 20.0] {
                for label in ["sh", "debian", "a-very-long-shell-distribution-name"] {
                    let mask = Rc::new(RefCell::new(None));
                    let recorded = mask.clone();
                    let (_, visual) = cx.add_window_view(|_, _| StatusProbe {
                        label: label.into(),
                        font_size,
                        mask,
                    });
                    let row = visual.debug_bounds("status-probe-row").unwrap();
                    let slot = visual.debug_bounds("status-probe-slot").unwrap();
                    let text = visual.debug_bounds("status-probe-label").unwrap();
                    assert!(text.size.width <= slot.size.width);
                    assert_eq!(
                        text.right(),
                        slot.right(),
                        "shell labels retain the 1.7 right edge"
                    );
                    if label == "sh" {
                        assert!(text.size.width < slot.size.width, "short labels stay intrinsic");
                    }
                    let clip = recorded.borrow().expect("status paint mask");
                    assert!(clip.right() > slot.right(), "glyph overhang must retain row padding");
                    assert!(clip.right() <= row.right(), "the outer row still clips overflow");
                }
            }
        }
    }

    #[test]
    fn finished_dot_is_an_event_so_the_tab_you_are_watching_never_shows_it() {
        // 你正盯着 agent 跑完：那个点在你眼前亮起没有任何信息量。
        assert_eq!(resting_activity(SidebarActivity::Done, true, false), SidebarActivity::Idle);
        // 后台跑完才留痕。
        assert_eq!(resting_activity(SidebarActivity::Done, false, false), SidebarActivity::Done);
    }

    #[test]
    fn ongoing_states_show_on_the_active_tab_too() {
        // 状态描述「此刻仍然如此」，看不看都成立——当前 tab 一样要画。
        for state in [
            SidebarActivity::Running,
            SidebarActivity::Paused,
            SidebarActivity::WaitingInput,
            SidebarActivity::Attention,
            SidebarActivity::CommandFailed,
            SidebarActivity::Failed,
        ] {
            assert_eq!(resting_activity(state, true, false), state);
            assert_eq!(resting_activity(state, false, false), state);
            // 响铃补位只从 Idle 起跳，不能盖掉任何进行中的状态。
            assert_eq!(resting_activity(state, false, true), state);
        }
    }

    /// 对勾是「完成」的第一阶段，跟圆点同属事件：当前 tab 一律不画。命令失败
    /// 不是事件——看一眼不等于处理完了，所以它留在当前 tab 上。
    #[test]
    fn completion_flash_follows_the_same_unattended_rule_as_the_dot() {
        assert_eq!(
            resting_activity(SidebarActivity::Completed, true, false),
            SidebarActivity::Idle
        );
        assert_eq!(
            resting_activity(SidebarActivity::Completed, false, false),
            SidebarActivity::Completed
        );
        assert_eq!(
            resting_activity(SidebarActivity::CommandFailed, true, false),
            SidebarActivity::CommandFailed
        );
    }

    #[test]
    fn background_bell_stands_in_for_a_finish_mark_but_only_while_unattended() {
        assert_eq!(resting_activity(SidebarActivity::Idle, false, true), SidebarActivity::Done);
        assert_eq!(resting_activity(SidebarActivity::Idle, true, true), SidebarActivity::Idle);
        assert_eq!(resting_activity(SidebarActivity::Idle, false, false), SidebarActivity::Idle);
    }
}
