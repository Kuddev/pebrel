use super::*;
use crate::ai_agents::AgentKind;
use crate::gpui_shell::assets::nav;

const PALETTE_AGENT_ICON_PX: f32 = 18.0;
const PALETTE_ACTION_SLOT_MIN_WIDTH: f32 = 88.0;

pub(super) struct PaletteRowColors {
    pub(super) foreground: gpui::Hsla,
    pub(super) muted: gpui::Hsla,
    pub(super) accent: gpui::Hsla,
    pub(super) border: gpui::Hsla,
    pub(super) surface_bg: gpui::Hsla,
    pub(super) hover_bg: gpui::Hsla,
    pub(super) selected_bg: gpui::Hsla,
    pub(super) dark: bool,
}

fn agent_svg_path(agent: AgentKind) -> Option<&'static str> {
    Some(match agent {
        AgentKind::Claude => nav::AGENT_CLAUDE,
        AgentKind::Codex => nav::AGENT_OPENAI,
        AgentKind::Gemini => "icons/nebula-provider-gemini.svg",
        AgentKind::OpenCode => nav::AGENT_OPENCODE,
        AgentKind::Cursor => nav::AGENT_CURSOR,
        AgentKind::Kimi => nav::AGENT_KIMI,
        AgentKind::Pi => nav::AGENT_PI,
        AgentKind::OhMyPi => nav::AGENT_OMP,
        AgentKind::Copilot => nav::AGENT_COPILOT,
        AgentKind::Grok => nav::AGENT_GROK,
        AgentKind::Hermes => nav::AGENT_HERMES,
        AgentKind::Qoder => nav::AGENT_QODER,
        AgentKind::Qwen => nav::AGENT_QWEN,
        AgentKind::CodeBuddy => nav::AGENT_CODEBUDDY,
        AgentKind::Antigravity => nav::AGENT_ANTIGRAVITY,
        _ => return None,
    })
}

fn agent_icon_tint(agent: AgentKind, foreground: gpui::Hsla) -> gpui::Hsla {
    match agent {
        AgentKind::Claude => gpui::rgb(0xD97757).into(),
        AgentKind::OhMyPi => gpui::rgb(0x9362EF).into(),
        _ => foreground,
    }
}

pub(super) fn palette_icon_element(
    workspace: &NebulaWorkspace,
    icon: &PaletteIcon,
    foreground: gpui::Hsla,
    dark: bool,
) -> gpui::AnyElement {
    match icon {
        PaletteIcon::Shell(shell) => {
            shell.element(PALETTE_ICON_PX, Some(foreground)).into_any_element()
        },
        PaletteIcon::Host(host) => {
            crate::gpui_shell::widgets::host_icon(host, PALETTE_ICON_PX, foreground)
                .into_any_element()
        },
        PaletteIcon::Agent(agent) => {
            if let Some(image) = crate::display::ai_logo_for_program(agent.slug())
                .and_then(|logo| workspace.sidebar_logo_images.get(&(logo, dark)))
            {
                img(image.clone()).size(px(PALETTE_AGENT_ICON_PX)).into_any_element()
            } else if let Some(path) = agent_svg_path(*agent) {
                Icon::default()
                    .path(path)
                    .size(px(PALETTE_AGENT_ICON_PX))
                    .text_color(agent_icon_tint(*agent, foreground))
                    .into_any_element()
            } else {
                Icon::new(IconName::Star).small().text_color(foreground).into_any_element()
            }
        },
        PaletteIcon::Symbol(path) => {
            Icon::default().path(path.clone()).small().text_color(foreground).into_any_element()
        },
    }
}

pub(super) fn palette_row_text(
    label: String,
    subtitle: Option<String>,
    foreground: gpui::Hsla,
    muted: gpui::Hsla,
) -> gpui::AnyElement {
    let Some(subtitle) = subtitle else {
        return div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_sm()
            .line_height(relative(1.0))
            .text_color(foreground)
            .child(label)
            .into_any_element();
    };
    v_flex()
        .flex_1()
        .min_w_0()
        .justify_center()
        .gap(px(2.0))
        .child(
            div()
                .w_full()
                .truncate()
                .text_sm()
                .line_height(relative(1.25))
                .text_color(foreground)
                .child(label),
        )
        .child(
            div()
                .w_full()
                .truncate()
                .text_size(px(11.5))
                .line_height(relative(1.2))
                .text_color(muted)
                .child(subtitle),
        )
        .into_any_element()
}

pub(super) fn palette_hover_actions_slot(
    ix: usize,
    hint: String,
    actions: Vec<PaletteHoverAction>,
    hover_group: SharedString,
    colors: &PaletteRowColors,
    cx: &mut Context<NebulaWorkspace>,
) -> gpui::AnyElement {
    let foreground = colors.foreground;
    let muted = colors.muted;
    let accent = colors.accent;
    let border = colors.border;
    let surface_bg = colors.surface_bg;
    let hover_bg = colors.hover_bg;
    let selected_bg = colors.selected_bg;
    let buttons = actions
        .into_iter()
        .enumerate()
        .map(|(action_ix, entry)| {
            let btn_action = entry.action;
            let button = h_flex()
                .id(SharedString::from(format!("command-palette-row-{ix}-action-{action_ix}")))
                .debug_selector(move || format!("command-palette-row-{ix}-action-{action_ix}"))
                .h(px(24.0))
                .px(px(9.0))
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .cursor_pointer()
                .text_size(px(12.0))
                .line_height(relative(1.0))
                .child(entry.label)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.command_palette_selected = ix;
                    this.run_workspace_palette_action(btn_action.clone(), window, cx);
                }));
            if entry.primary {
                button
                    .bg(accent.opacity(0.18))
                    .border_color(accent.opacity(0.36))
                    .text_color(foreground)
                    .hover(move |style| style.bg(accent.opacity(0.28)))
                    .active(move |style| style.bg(accent.opacity(0.36)))
            } else {
                button
                    .bg(surface_bg.opacity(0.65))
                    .border_color(border)
                    .text_color(muted)
                    .hover(move |style| {
                        style
                            .bg(hover_bg)
                            .border_color(foreground.opacity(0.22))
                            .text_color(foreground)
                    })
                    .active(move |style| style.bg(selected_bg))
            }
        })
        .collect::<Vec<_>>();

    h_flex()
        .relative()
        .flex_shrink_0()
        .min_w(px(PALETTE_ACTION_SLOT_MIN_WIDTH))
        .items_center()
        .justify_end()
        .child(
            h_flex()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .items_center()
                .justify_end()
                .group_hover(hover_group.clone(), |time| time.invisible())
                .child(div().whitespace_nowrap().text_size(px(12.0)).text_color(muted).child(hint)),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(6.0))
                .invisible()
                .group_hover(hover_group, |bar| bar.visible())
                .children(buttons),
        )
        .into_any_element()
}
