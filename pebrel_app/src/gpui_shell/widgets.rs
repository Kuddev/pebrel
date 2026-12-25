//! Shell 品牌图标资产，以及设置控件的两个薄适配层。
//!
//! 两类控件共用组件库 Button 的输入、键盘焦点与禁用行为。开关的轨道、
//! 滑块和过渡由 `switch` 呈现；设置动作通过语义 variant 取色。
//!
//! 文件末尾用注释保留了原来的自绘实现（**废案**）：液态胶囊开关（48×26、
//! 四通道 Tween、`LiquidToggle` 过冲）与 130ms 过渡的文字按钮。它们把旧壳
//! 复刻得很准，但为此在业务侧长期维护一套平行的控件渲染与动画时钟，代价
//! 超过了那点手感差异。留着是因为几何与配色推导有据可查，将来若要给某个
//! 控件重新做动效，从这里抄比重新推一遍快。

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderImage, RenderOnce, SharedString, Styled as _, Window, div, px,
};
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use image::Frame;

use crate::display::program_identity::{identity_icon_scale, render_shell_artwork};
use crate::shell_detect::ShellArtwork;

/// Text and image readers present the same in-flight byte counts.
pub(super) fn file_read_progress(
    language: crate::i18n::UiLanguage,
    received: u64,
    total: Option<u64>,
) -> String {
    fn amount(bytes: u64) -> String {
        if bytes >= 1024 * 1024 {
            format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
        } else if bytes >= 1024 {
            format!("{:.1} KiB", bytes as f64 / 1024.0)
        } else {
            format!("{bytes} B")
        }
    }
    if received == 0 && total.is_none() {
        return language.text(crate::i18n::Message::EditorLoading).to_owned();
    }
    language.format(
        crate::i18n::Message::EditorLoadingProgress,
        &[
            ("received", &amount(received)),
            ("total", &total.map(amount).unwrap_or_else(|| "?".into())),
        ],
    )
}

#[derive(Clone)]
struct IdentityTextureSource {
    artwork: ShellArtwork,
    side: u32,
    ink: [u8; 3],
}

impl std::hash::Hash for IdentityTextureSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // The compressed sources are immutable. Hash the asset identity, not its contents.
        state.write_usize(self.artwork.svg().as_ptr() as usize);
        state.write_usize(self.artwork.svg().len());
        state.write_u32(self.side);
        state.write_u8(u8::from(matches!(self.artwork, ShellArtwork::Color(_))));
        state.write(&self.ink);
    }
}

struct IdentityTexture;

impl gpui::Asset for IdentityTexture {
    type Source = IdentityTextureSource;
    type Output = Option<Arc<RenderImage>>;

    fn load(
        source: Self::Source,
        _: &mut App,
    ) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        async move {
            let (mut rgba, width, height) =
                render_shell_artwork(source.artwork, source.ink, source.side)?;
            // GPUI RenderImage stores BGRA.
            for pixel in rgba.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            let rgba = image::RgbaImage::from_raw(width, height, rgba)?;
            Some(Arc::new(RenderImage::new([Frame::new(rgba)])))
        }
    }
}

#[derive(IntoElement)]
pub(crate) struct IdentityIcon {
    artwork: Option<ShellArtwork>,
    glyph: char,
    side: f32,
    color: Option<gpui::Hsla>,
}

pub(crate) fn identity_icon(
    artwork: Option<ShellArtwork>,
    glyph: char,
    side: f32,
    color: Option<gpui::Hsla>,
) -> IdentityIcon {
    IdentityIcon { artwork, glyph, side, color }
}

impl RenderOnce for IdentityIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        if let Some(artwork) = self.artwork {
            let ink = match artwork {
                ShellArtwork::Color(_) => [0; 3],
                ShellArtwork::Monochrome(_) => {
                    let rgb: gpui::Rgba = color.into();
                    [rgb.r, rgb.g, rgb.b].map(|channel| (channel * 255.0).round() as u8)
                },
            };
            let side = (self.side * window.scale_factor()).round().clamp(1.0, 512.0) as u32;
            if let Some(image) = window
                .use_asset::<IdentityTexture>(&IdentityTextureSource { artwork, side, ink }, cx)
                .flatten()
            {
                return gpui::img(image)
                    .size(px(self.side))
                    .flex_shrink_0()
                    .opacity(if matches!(artwork, ShellArtwork::Color(_)) { 1.0 } else { color.a })
                    .into_any_element();
            }
        }
        centered_glyph(self.glyph, self.side, color)
    }
}

pub(crate) fn host_icon(
    icon: &crate::display::ui::os_icons::OsIcon,
    side: f32,
    color: gpui::Hsla,
) -> IdentityIcon {
    identity_icon(crate::shell_detect::linux_artwork(icon.id), icon.glyph, side, Some(color))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ShellIcon {
    artwork: Option<ShellArtwork>,
    glyph: char,
}

impl ShellIcon {
    pub(super) fn new(id: &str) -> Self {
        Self {
            artwork: crate::shell_detect::shell_artwork(id),
            glyph: crate::shell_detect::icon_for_id(id).chars().next().unwrap_or('\u{ea85}'),
        }
    }

    #[cfg(test)]
    pub(super) fn glyph(self) -> char {
        self.glyph
    }

    pub(super) fn element(self, side: f32, color: Option<gpui::Hsla>) -> IdentityIcon {
        identity_icon(self.artwork, self.glyph, side, color)
    }
}

/// Read the vector outline: some platform text systems return advance metrics
/// for typographic bounds, which include the blank space around the glyph.
fn host_symbol_geometry(glyph: char, side: f32) -> Option<(Pixels, gpui::Point<Pixels>)> {
    static SYMBOLS: std::sync::OnceLock<Option<ttf_parser::Face<'static>>> =
        std::sync::OnceLock::new();
    let face = SYMBOLS
        .get_or_init(|| ttf_parser::Face::parse(crate::font_install::SYMBOL_FONT_BYTES, 0).ok())
        .as_ref()?;
    let bounds = face.glyph_bounding_box(face.glyph_index(glyph)?)?;
    let x0 = f32::from(bounds.x_min);
    let x1 = f32::from(bounds.x_max);
    let y0 = f32::from(bounds.y_min);
    let y1 = f32::from(bounds.y_max);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let scale = side * identity_icon_scale(x1 - x0, y1 - y0);
    // Font outline coordinates are relative to the baseline with positive Y upwards.
    let center = gpui::point(px((x0 + x1) * 0.5 * scale), px(-(y0 + y1) * 0.5 * scale));
    Some((px(f32::from(face.units_per_em()) * scale), center))
}

/// Center the glyph's ink, not its monospace advance or the surrounding text line.
fn centered_glyph(glyph: char, side: f32, color: gpui::Hsla) -> gpui::AnyElement {
    let geometry = if matches!(glyph, '\u{f489}' | '\u{ea85}') {
        None
    } else {
        host_symbol_geometry(glyph, side)
    };
    let Some((font_size, ink_center)) = geometry else {
        return Icon::new(Icon::empty())
            .path(crate::gpui_shell::assets::nav::TERMINAL)
            .size(px(side))
            .text_color(color)
            .into_any_element();
    };
    gpui::canvas(
        move |bounds, window, _| {
            let text: SharedString = glyph.to_string().into();
            let line = window.text_system().shape_line(
                text.clone(),
                font_size,
                &[gpui::TextRun {
                    len: text.len(),
                    font: gpui::font(crate::font_install::SYMBOL_FONT_FAMILY),
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }],
                None,
            );
            let height = line.ascent + line.descent;
            let origin = bounds.center() - ink_center - gpui::point(px(0.0), line.ascent);
            (line, origin, height)
        },
        |_, (line, origin, height), window, cx| {
            if let Err(error) = line.paint(origin, height, gpui::TextAlign::Left, None, window, cx)
            {
                log::warn!("Unable to paint terminal identity icon: {error}");
            }
        },
    )
    .size(px(side))
    .into_any_element()
}

/// Desktop form controls keep their padding even with a small UI font.
pub(crate) const SETTINGS_HIT_SIZE: f32 = 44.0;

pub(crate) fn settings_control_height(cx: &App) -> gpui::Pixels {
    (cx.theme().font_size * 2.0).max(px(SETTINGS_HIT_SIZE))
}

/// Transparent settings action with a restrained, neutral interaction wash.
/// Outline uses the shared border; unlike upstream outline it has no input fill.
pub(crate) fn settings_button(button: Button, outlined: bool, cx: &App) -> Button {
    button
        .with_size(gpui_component::Size::Medium)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(if outlined {
                    cx.theme().foreground
                } else {
                    cx.theme().muted_foreground
                })
                .hover(cx.theme().foreground.opacity(0.045))
                .active(cx.theme().foreground.opacity(0.08)),
        )
        .when(outlined, |button| button.border_1().border_color(cx.theme().border))
        .h(settings_control_height(cx))
        .px(px(12.0))
        .rounded(px(6.0))
}

/// Icon-only actions keep a square hit area without text-button side padding.
pub(crate) fn settings_icon_button(button: Button, cx: &App) -> Button {
    settings_button(button, false, cx).w(px(SETTINGS_HIT_SIZE)).px_0()
}

/// A compact select keeps room for the text when the UI font grows.
pub(crate) fn settings_select_height(cx: &App) -> gpui::Pixels {
    (cx.theme().font_size + px(12.0)).max(px(30.0))
}

/// The select keeps its native popup and keyboard handling; this frame supplies
/// the transparent resting surface and visible pointer feedback.
pub(crate) fn settings_select_frame(
    id: impl Into<ElementId>,
    control: impl IntoElement,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let hover = cx.theme().foreground.opacity(if cx.theme().is_dark() { 0.08 } else { 0.06 });
    let edge = cx.theme().muted_foreground.opacity(0.65);
    div()
        .id(id)
        .h(settings_select_height(cx))
        .rounded(px(8.0))
        .border_1()
        .border_color(cx.theme().border)
        .text_color(cx.theme().foreground)
        .cursor_pointer()
        .hover(move |frame| frame.bg(hover).border_color(edge))
        .child(control)
}

pub(crate) const TOOLBAR_BUTTON_SIZE: f32 = 32.0;
pub(crate) const TOOLBAR_ICON_SIZE: f32 = 16.0;
pub(crate) const TOOLBAR_BUTTON_RADIUS: f32 = 6.0;

/// Toolbar glyphs and their hover/hit surfaces have independent logical sizes.
/// Ghost buttons default to an arrow cursor, so only enabled ones get the pointer.
pub(crate) fn toolbar_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    disabled: bool,
) -> Button {
    Button::new(id)
        .icon(Icon::new(icon).size(px(TOOLBAR_ICON_SIZE)))
        .ghost()
        .size(px(TOOLBAR_BUTTON_SIZE))
        .rounded(px(TOOLBAR_BUTTON_RADIUS))
        .disabled(disabled)
        .when(!disabled, |button| button.cursor_pointer())
}

/// 标题栏开关按钮的激活态：在保留图标本身状态切换之外，叠加一层轻中性圆角底块。
pub(crate) fn toolbar_button_active(
    button: Button,
    active: bool,
    disabled: bool,
    cx: &App,
) -> Button {
    let fg = cx.theme().foreground;
    let dark = cx.theme().is_dark();
    let rest_bg = fg.opacity(if dark { 0.11 } else { 0.08 });
    let hover_bg = fg.opacity(if dark { 0.16 } else { 0.12 });
    let press_bg = fg.opacity(if dark { 0.20 } else { 0.16 });
    button.toggled(active).when(active && !disabled, |button| {
        button.custom(
            ButtonCustomVariant::new(cx)
                .color(rest_bg)
                .foreground(fg)
                .hover(hover_bg)
                .active(press_bg),
        )
    })
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "widgets_tests.rs"]
mod tests;

mod switch;
pub use switch::NebulaSwitch;
pub(crate) mod segmented;

/// 设置行动作按钮。组件库 `Button` 的转发壳，四个 kind 映射到它的 variant。
#[derive(IntoElement)]
pub struct NebulaButton {
    key: SharedString,
    label: SharedString,
    kind: NebulaButtonKind,
    disabled: bool,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

/// Decorative anchor for a device card, distinct from a button's hit target.
/// Shared by phone pairing and SSH cards; theme roles keep light/dark contrast.
pub(crate) fn device_icon_anchor(icon: impl Into<Icon>, cx: &App) -> gpui::Div {
    device_icon_container(cx)
        .child(Icon::new(icon).size(px(18.0)).text_color(cx.theme().muted_foreground))
}

/// The same anchor can host a meaningful OS/font glyph without replacing it.
pub(crate) fn device_icon_container(cx: &App) -> gpui::Div {
    div()
        .size(px(36.0))
        .flex_shrink_0()
        .rounded(px(6.0))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .flex()
        .items_center()
        .justify_center()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NebulaButtonKind {
    Default,
    Primary,
    Outline,
    Danger,
}

impl NebulaButton {
    pub fn new(key: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: SharedString::default(),
            kind: NebulaButtonKind::Default,
            disabled: false,
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn primary(mut self) -> Self {
        self.kind = NebulaButtonKind::Primary;
        self
    }

    pub fn outline(mut self) -> Self {
        self.kind = NebulaButtonKind::Outline;
        self
    }

    pub fn danger(mut self) -> Self {
        self.kind = NebulaButtonKind::Danger;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click<F>(mut self, handler: F) -> Self
    where
        F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for NebulaButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.key.clone();
        let button = Button::new(ElementId::Name(format!("nebula-btn-{}", self.key).into()))
            .debug_selector(move || format!("nebula-btn-{key}"))
            .h(settings_control_height(cx))
            .px(px(12.0))
            .label(self.label)
            .disabled(self.disabled);
        let button = match self.kind {
            NebulaButtonKind::Default => settings_button(button, false, cx),
            NebulaButtonKind::Outline => settings_button(button, true, cx),
            NebulaButtonKind::Primary => button.primary(),
            NebulaButtonKind::Danger => button.danger().outline(),
        };
        button.when_some(self.on_click, |button, on_click| {
            button.on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_click(event, window, cx);
            })
        })
    }
}

// ─────────────────────────────────────────────────────────────────────
// 废案：自绘控件（液态胶囊开关 + 130ms 过渡按钮）。见模块文档。
// ─────────────────────────────────────────────────────────────────────
// const TRACK_W: f32 = 48.0;
// const TRACK_H: f32 = 26.0;
// const KNOB: f32 = 20.0;
// const INSET: f32 = 2.0;
// const TRAVEL: f32 = 24.0;
// const STRETCH: f32 = 8.0;
// const POSITION_MS: Duration = Duration::from_millis(400);
// const STRETCH_MS: Duration = Duration::from_millis(250);
// const COLOR_MS: Duration = Duration::from_millis(300);
//
// /// 与旧壳 `display/mod.rs::SettingsToggleAnim` 同一套四通道。
// /// `position` 不夹到 0/1：`Easing::LiquidToggle` 的过冲就是灵动来源。
// struct SwitchAnim {
//     clock: MotionClock,
//     position: Tween,
//     stretch: Tween,
//     color: Tween,
//     hover: Tween,
// }
//
// impl SwitchAnim {
//     fn new(on: bool) -> Self {
//         let value = if on { 1.0 } else { 0.0 };
//         Self {
//             clock: MotionClock::default(),
//             position: Tween::new(value),
//             stretch: Tween::new(0.0),
//             color: Tween::new(value),
//             hover: Tween::new(0.0),
//         }
//     }
//
//     fn step(&mut self, on: bool, pressed: bool, hovered: bool) -> ToggleMotion {
//         let position = if on { if pressed { 16.0 / 24.0 } else { 1.0 } } else { 0.0 };
//         let color = if on { 1.0 } else { 0.0 };
//         let stretch = if pressed { 1.0 } else { 0.0 };
//         let hover = if hovered { 1.0 } else { 0.0 };
//         if (self.position.target() - position).abs() > f32::EPSILON {
//             self.position.animate_to(
//                 position,
//                 POSITION_MS,
//                 Easing::LiquidToggle,
//                 MotionPolicy::Full,
//             );
//         }
//         if (self.stretch.target() - stretch).abs() > f32::EPSILON {
//             self.stretch.animate_to(stretch, STRETCH_MS, Easing::CssStandard, MotionPolicy::Full);
//         }
//         if (self.color.target() - color).abs() > f32::EPSILON {
//             self.color.animate_to(color, COLOR_MS, Easing::CssEase, MotionPolicy::Full);
//         }
//         if (self.hover.target() - hover).abs() > f32::EPSILON {
//             self.hover.animate_to(hover, COLOR_MS, Easing::CssEase, MotionPolicy::Full);
//         }
//         let frame = self.clock.tick();
//         self.position.step(frame);
//         self.stretch.step(frame);
//         self.color.step(frame);
//         self.hover.step(frame);
//         self.value()
//     }
//
//     fn value(&self) -> ToggleMotion {
//         ToggleMotion {
//             position: self.position.value(),
//             stretch: self.stretch.value().clamp(0.0, 1.0),
//             color: self.color.value().clamp(0.0, 1.0),
//             hover: self.hover.value().clamp(0.0, 1.0),
//         }
//     }
//
//     fn animating(&self, on: bool, pressed: bool, hovered: bool) -> bool {
//         let position = if on { if pressed { 16.0 / 24.0 } else { 1.0 } } else { 0.0 };
//         let color = if on { 1.0 } else { 0.0 };
//         let stretch = if pressed { 1.0 } else { 0.0 };
//         let hover = if hovered { 1.0 } else { 0.0 };
//         [
//             (self.position, position),
//             (self.stretch, stretch),
//             (self.color, color),
//             (self.hover, hover),
//         ]
//         .into_iter()
//         .any(|(tween, target)| tween.is_active() || (tween.value() - target).abs() > 0.004)
//     }
// }
//
// /// 旧壳设置行的液态胶囊开关。
// ///
// /// 几何对照 `push_toggle`：胶囊 48×26 圆角 13，knob 20×20、inset 2，
// /// `kx = inset + 24*position`，`knob_w = 20 + 8*stretch`。四通道走
// /// [`crate::motion::Tween`] + `LiquidToggle` / `CssEase` / `CssStandard`，
// /// 不是组件库 `Switch`，也不是单次 0.3s ease_in_out。
// #[derive(IntoElement)]
// pub struct NebulaSwitch {
//     key: SharedString,
//     checked: bool,
//     disabled: bool,
//     on_click: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
// }
//
// impl NebulaSwitch {
//     pub fn new(key: impl Into<SharedString>) -> Self {
//         Self { key: key.into(), checked: false, disabled: false, on_click: None }
//     }
//
//     pub fn checked(mut self, checked: bool) -> Self {
//         self.checked = checked;
//         self
//     }
//
//     #[allow(dead_code)]
//     pub fn disabled(mut self, disabled: bool) -> Self {
//         self.disabled = disabled;
//         self
//     }
//
//     pub fn on_click<F>(mut self, handler: F) -> Self
//     where
//         F: Fn(&bool, &mut Window, &mut App) + 'static,
//     {
//         self.on_click = Some(Rc::new(handler));
//         self
//     }
// }
//
// /// u8 通道混色（旧壳 `widgets::mix_color` 的语义），返回 gpui 颜色。
// fn mix(start: Rgba, end: Rgba, t: f32) -> gpui::Rgba {
//     let t = t.clamp(0.0, 1.0);
//     let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) / 255.0;
//     gpui::Rgba {
//         r: channel(start.r, end.r),
//         g: channel(start.g, end.g),
//         b: channel(start.b, end.b),
//         a: channel(start.a, end.a),
//     }
// }
//
// /// `overlay`（带 alpha）盖到 `base`（不透明）上（旧壳 `surface::over` 语义）。
// fn over(overlay: Rgba, base: gpui::Rgba) -> gpui::Rgba {
//     let alpha = f32::from(overlay.a) / 255.0;
//     let channel = |o: u8, b: f32| b + (f32::from(o) / 255.0 - b) * alpha;
//     gpui::Rgba {
//         r: channel(overlay.r, base.r),
//         g: channel(overlay.g, base.g),
//         b: channel(overlay.b, base.b),
//         a: base.a,
//     }
// }
//
// fn over_rgba(overlay: Rgba, base: Rgba) -> Rgba {
//     let alpha = f32::from(overlay.a) / 255.0;
//     let channel = |o: u8, b: u8| {
//         (f32::from(b) + (f32::from(o) - f32::from(b)) * alpha).round().clamp(0.0, 255.0) as u8
//     };
//     Rgba::new(
//         channel(overlay.r, base.r),
//         channel(overlay.g, base.g),
//         channel(overlay.b, base.b),
//         base.a,
//     )
// }
//
// fn to_hsla(color: gpui::Rgba) -> Hsla {
//     color.into()
// }
//
// impl RenderOnce for NebulaSwitch {
//     fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
//         let sk = crate::gpui_shell::theme::chrome_theme_resolved(cx).skin();
//         let checked = self.checked;
//         let disabled = self.disabled;
//
//         let pressed_id = ElementId::Name(format!("nebula-switch-pressed-{}", self.key).into());
//         let pressed = window.use_keyed_state(pressed_id, cx, |_, _| false);
//         let hover_id = ElementId::Name(format!("nebula-switch-hover-{}", self.key).into());
//         let hovered = window.use_keyed_state(hover_id, cx, |_, _| false);
//         let anim_id = ElementId::Name(format!("nebula-switch-anim-{}", self.key).into());
//         let anim = window.use_keyed_state(anim_id, cx, |_, _| SwitchAnim::new(checked));
//
//         let is_pressed = !disabled && *pressed.read(cx);
//         let is_hovered = !disabled && *hovered.read(cx);
//         let motion = anim.update(cx, |anim, _| anim.step(checked, is_pressed, is_hovered));
//         if !disabled && anim.read(cx).animating(checked, is_pressed, is_hovered) {
//             window.request_animation_frame();
//         }
//
//         let hover_ink = Rgba::new(sk.icon_hover.r, sk.icon_hover.g, sk.icon_hover.b, 255);
//         let border = mix(sk.toggle_border_off, sk.toggle_border_on, motion.color);
//         let border = mix(
//             Rgba::new(
//                 (border.r * 255.0).round() as u8,
//                 (border.g * 255.0).round() as u8,
//                 (border.b * 255.0).round() as u8,
//                 (border.a * 255.0).round() as u8,
//             ),
//             hover_ink,
//             motion.hover * 0.14,
//         );
//         let track = mix(sk.toggle_track_off, sk.toggle_track_on, motion.color);
//         let track = over(
//             Rgba::new(
//                 sk.icon_hover.r,
//                 sk.icon_hover.g,
//                 sk.icon_hover.b,
//                 (motion.hover * 12.0) as u8,
//             ),
//             track,
//         );
//         let knob = mix(sk.knob_off, sk.knob_on, motion.color);
//         let knob_w = KNOB + STRETCH * motion.stretch;
//         let kx = INSET + TRAVEL * motion.position;
//         let ky = (TRACK_H - KNOB) / 2.0;
//         let border_hsla = to_hsla(border);
//         let track_hsla = to_hsla(track);
//         let knob_hsla = to_hsla(knob);
//
//         let face = canvas(
//             |_, _, _| {},
//             move |bounds, _, window, _| {
//                 let ox = f32::from(bounds.origin.x);
//                 let oy = f32::from(bounds.origin.y);
//                 let mut quad = |x: f32, y: f32, w: f32, h: f32, r: f32, bg: Hsla| {
//                     window.paint_quad(
//                         fill(
//                             Bounds::new(
//                                 point(px(ox + x), px(oy + y)),
//                                 size(px(w.max(0.0)), px(h.max(0.0))),
//                             ),
//                             bg,
//                         )
//                         .corner_radii(px(r.max(0.0))),
//                     );
//                 };
//                 // 发丝描边：整胶囊 border，再 inset 1px 铺轨道（旧壳 push_stroke）。
//                 quad(0.0, 0.0, TRACK_W, TRACK_H, TRACK_H * 0.5, border_hsla);
//                 quad(1.0, 1.0, TRACK_W - 2.0, TRACK_H - 2.0, (TRACK_H - 2.0) * 0.5, track_hsla);
//                 quad(kx, ky, knob_w, KNOB, KNOB * 0.5, knob_hsla);
//             },
//         )
//         .w(px(TRACK_W))
//         .h(px(TRACK_H));
//
//         div()
//             .id(ElementId::Name(format!("nebula-switch-{}", self.key).into()))
//             .flex_shrink_0()
//             .w(px(TRACK_W))
//             .h(px(TRACK_H))
//             .rounded(px(TRACK_H / 2.0))
//             .when(disabled, |wrapper| wrapper.opacity(0.45).cursor_default())
//             .when(!disabled, |wrapper| wrapper.cursor_pointer())
//             .child(face)
//             .when(!disabled, |wrapper| {
//                 let pressed_down = pressed.clone();
//                 let pressed_up = pressed;
//                 let hover_state = hovered;
//                 wrapper
//                     .on_hover(move |hovered, _, cx| {
//                         let _ = hover_state.update(cx, |state, _| *state = *hovered);
//                     })
//                     .on_mouse_down(gpui::MouseButton::Left, {
//                         let on_click = self.on_click.clone();
//                         move |_, window, cx| {
//                             cx.stop_propagation();
//                             let _ = pressed_down.update(cx, |state, _| *state = true);
//                             if let Some(on_click) = on_click.as_ref() {
//                                 on_click(&!checked, window, cx);
//                             }
//                         }
//                     })
//                     .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
//                         let _ = pressed_up.update(cx, |state, _| *state = false);
//                     })
//             })
//     }
// }
//
// const BUTTON_H: f32 = 30.0;
// const BUTTON_PX: f32 = 13.0;
// const BUTTON_DURATION: Duration = Duration::from_millis(130);
//
// /// 旧壳设置行的文字按钮。
// ///
// /// 对照两处权威，不对照组件库 `Button`：
// /// - 几何：旧壳 `row_action_rect`（高 30）+ HTML `.bt`（`padding: 0 13px`，
// ///   圆角走 chrome `UI_CORNER_RADIUS_LOGICAL`）；
// /// - 动效：HTML `.bt { transition: all .13s }`，hover 只插值底/边/字色，
// ///   不改尺寸（旧壳 `push_button_frame`：「hover 只改亮度，不改尺寸」）；
// /// - 配色：默认态 = `action_button` 的 `sk.surface` → `sk.hover`；描边态 =
// ///   `push_outline_button` 的发丝 + panel；主按钮 = accent 实心再按亮度抬。
// #[derive(IntoElement)]
// pub struct NebulaButton {
//     key: SharedString,
//     label: SharedString,
//     kind: NebulaButtonKind,
//     disabled: bool,
//     on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
// }
//
// #[derive(Clone, Copy, PartialEq, Eq)]
// enum NebulaButtonKind {
//     Default,
//     Primary,
//     Outline,
//     Danger,
// }
//
// impl NebulaButton {
//     pub fn new(key: impl Into<SharedString>) -> Self {
//         Self {
//             key: key.into(),
//             label: SharedString::default(),
//             kind: NebulaButtonKind::Default,
//             disabled: false,
//             on_click: None,
//         }
//     }
//
//     pub fn label(mut self, label: impl Into<SharedString>) -> Self {
//         self.label = label.into();
//         self
//     }
//
//     pub fn primary(mut self) -> Self {
//         self.kind = NebulaButtonKind::Primary;
//         self
//     }
//
//     pub fn outline(mut self) -> Self {
//         self.kind = NebulaButtonKind::Outline;
//         self
//     }
//
//     pub fn danger(mut self) -> Self {
//         self.kind = NebulaButtonKind::Danger;
//         self
//     }
//
//     pub fn disabled(mut self, disabled: bool) -> Self {
//         self.disabled = disabled;
//         self
//     }
//
//     pub fn on_click<F>(mut self, handler: F) -> Self
//     where
//         F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
//     {
//         self.on_click = Some(Rc::new(handler));
//         self
//     }
// }
//
// fn rgb_rgba(c: crate::display::color::Rgb) -> Rgba {
//     Rgba::new(c.r, c.g, c.b, 255)
// }
//
// fn mix_rgba(start: Rgba, end: Rgba, t: f32) -> Rgba {
//     let t = t.clamp(0.0, 1.0);
//     let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
//     Rgba::new(
//         channel(start.r, end.r),
//         channel(start.g, end.g),
//         channel(start.b, end.b),
//         channel(start.a, end.a),
//     )
// }
//
// fn button_palette(
//     kind: NebulaButtonKind,
//     sk: &crate::display::ui::theme::Skin,
// ) -> (Rgba, Rgba, Rgba, Rgba, Rgba, Rgba) {
//     // (bg0, bg1, border0, border1, fg0, fg1)
//     let ink = rgb_rgba(sk.ink);
//     let ink_dim = rgb_rgba(sk.ink_dim);
//     let transparent = Rgba::new(0, 0, 0, 0);
//     let hover_line = mix_rgba(sk.hairline, rgb_rgba(sk.icon_hover), 0.14);
//     match kind {
//         NebulaButtonKind::Default => (sk.surface, sk.hover, sk.hairline, hover_line, ink_dim, ink),
//         NebulaButtonKind::Outline => (sk.panel, sk.hover, sk.hairline, hover_line, ink_dim, ink),
//         NebulaButtonKind::Primary => {
//             let rest = Rgba::opaque(sk.accent);
//             let wash =
//                 if sk.is_light { Rgba::new(0, 0, 0, 20) } else { Rgba::new(255, 255, 255, 26) };
//             let hover = over_rgba(wash, rest);
//             let on_accent = rgb_rgba(sk.ink_on_accent);
//             (rest, hover, transparent, transparent, on_accent, on_accent)
//         },
//         NebulaButtonKind::Danger => {
//             let wash = Rgba::new(sk.danger.r, sk.danger.g, sk.danger.b, 28);
//             let line = Rgba::new(sk.danger.r, sk.danger.g, sk.danger.b, 90);
//             (transparent, wash, transparent, line, sk.danger, sk.danger)
//         },
//     }
// }
//
// impl RenderOnce for NebulaButton {
//     fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
//         let sk = crate::gpui_shell::theme::chrome_theme_resolved(cx).skin();
//         let disabled = self.disabled;
//         let kind = self.kind;
//         let (bg0, bg1, border0, border1, fg0, fg1) = button_palette(kind, &sk);
//         let stroked = !matches!(kind, NebulaButtonKind::Primary);
//
//         let hover_id = ElementId::Name(format!("nebula-btn-hover-{}", self.key).into());
//         let hover = window.use_keyed_state(hover_id, cx, |_, _| false);
//         let hovered = !disabled && *hover.read(cx);
//
//         let settled_id = ElementId::Name(format!("nebula-btn-settled-{}", self.key).into());
//         let settled = window.use_keyed_state(settled_id, cx, |_, _| false);
//         let animate = !disabled && *settled.read(cx) != hovered;
//         if animate {
//             let settled = settled.clone();
//             cx.spawn(async move |cx| {
//                 cx.background_executor().timer(BUTTON_DURATION).await;
//                 let _ = settled.update(cx, |state, _| *state = hovered);
//             })
//             .detach();
//         }
//
//         let bg_of = move |t: f32| mix(bg0, bg1, t);
//         let border_of = move |t: f32| mix(border0, border1, t);
//         let fg_of = move |t: f32| mix(fg0, fg1, t);
//
//         let face = div()
//             .h(px(BUTTON_H))
//             .px(px(BUTTON_PX))
//             .flex()
//             .items_center()
//             .justify_center()
//             .flex_shrink_0()
//             .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
//             .when(stroked, |face| face.border_1())
//             .child(self.label);
//         let face = if animate {
//             face.with_animation(
//                 ElementId::NamedInteger(
//                     format!("nebula-btn-face-{}", self.key).into(),
//                     hovered as u64,
//                 ),
//                 Animation::new(BUTTON_DURATION).with_easing(ease_in_out),
//                 move |face, delta| {
//                     let t = if hovered { delta } else { 1.0 - delta };
//                     face.bg(bg_of(t)).border_color(border_of(t)).text_color(fg_of(t))
//                 },
//             )
//             .into_any_element()
//         } else {
//             let t = if hovered { 1.0 } else { 0.0 };
//             face.bg(bg_of(t)).border_color(border_of(t)).text_color(fg_of(t)).into_any_element()
//         };
//
//         div()
//             .id(ElementId::Name(format!("nebula-btn-{}", self.key).into()))
//             .flex_shrink_0()
//             .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
//             .when(disabled, |wrapper| wrapper.opacity(0.45).cursor_default())
//             .when(!disabled, |wrapper| wrapper.cursor_pointer())
//             .child(face)
//             .when(!disabled, |wrapper| {
//                 let hover_enter = hover.clone();
//                 wrapper
//                     .on_hover(move |hovered, _, cx| {
//                         let _ = hover_enter.update(cx, |state, _| *state = *hovered);
//                     })
//                     .when_some(self.on_click, |wrapper, on_click| {
//                         wrapper.on_click(move |event, window, cx| {
//                             cx.stop_propagation();
//                             on_click(event, window, cx);
//                         })
//                     })
//             })
//     }
// }
//
