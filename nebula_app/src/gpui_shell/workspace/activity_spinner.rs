//! Keep activity motion outside the cached workspace content.

use super::*;

mod cadence;
#[cfg(all(test, feature = "gpui-test-support"))]
pub(super) use cadence::FRAME_INTERVAL;
use cadence::FrameCadence;

pub(super) struct ActivityAnimation {
    content: Entity<WorkspaceContent>,
    pub(super) layer: Entity<SpinnerLayer>,
    pub(super) badges: Vec<SpinnerPaint>,
    cadence: FrameCadence,
    pub(super) phase: f32,
    pub(super) last: std::time::Instant,
    pub(super) frame_task: Option<gpui::Task<()>>,
    pub(super) visible: std::cell::Cell<bool>,
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(super) content_renders: usize,
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(super) painted_frames: std::cell::Cell<u64>,
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(super) painted_phase: std::cell::Cell<Option<f32>>,
}

impl ActivityAnimation {
    pub(super) fn new(cx: &mut Context<NebulaWorkspace>) -> Self {
        let workspace = cx.entity();
        let weak = workspace.downgrade();
        Self {
            content: cx.new(|cx| WorkspaceContent::new(workspace, cx)),
            layer: cx.new(|_| SpinnerLayer(weak)),
            badges: Vec::new(),
            cadence: FrameCadence::default(),
            phase: 0.0,
            last: cx.background_executor().now(),
            frame_task: None,
            visible: std::cell::Cell::new(false),
            #[cfg(all(test, feature = "gpui-test-support"))]
            content_renders: 0,
            #[cfg(all(test, feature = "gpui-test-support"))]
            painted_frames: std::cell::Cell::new(0),
            #[cfg(all(test, feature = "gpui-test-support"))]
            painted_phase: std::cell::Cell::new(None),
        }
    }
}

pub(super) struct WorkspaceContent {
    workspace: gpui::WeakEntity<NebulaWorkspace>,
    _changed: Subscription,
}

impl WorkspaceContent {
    pub(super) fn new(workspace: Entity<NebulaWorkspace>, cx: &mut Context<Self>) -> Self {
        Self {
            workspace: workspace.downgrade(),
            _changed: cx.observe(&workspace, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for WorkspaceContent {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.workspace
            .update(cx, |workspace, cx| workspace.render_content(window, cx).into_any_element())
            .unwrap_or_else(|_| div().into_any_element())
    }
}

pub(super) struct SpinnerPaint {
    bounds: Bounds<Pixels>,
    mask: gpui::ContentMask<Pixels>,
    color: gpui::Rgba,
}

pub(super) struct SpinnerLayer(pub(super) gpui::WeakEntity<NebulaWorkspace>);

impl SpinnerPaint {
    fn paint(&self, phase: f32, window: &mut Window, cx: &App) {
        let center = self.bounds.center();
        let scale = window.scale_factor();
        let transform = gpui::TransformationMatrix::unit()
            .translate(center.scale(scale))
            .rotate(gpui::radians(phase * std::f32::consts::TAU))
            .translate(center.scale(-scale));
        window.with_content_mask(Some(self.mask), |window| {
            if let Err(error) = window.paint_svg(
                self.bounds,
                "icons/nebula-spinner-arc.svg".into(),
                None,
                transform,
                self.color.into(),
                cx,
            ) {
                log::warn!("cannot draw activity spinner: {error}");
            }
        });
    }
}

impl Render for SpinnerLayer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let workspace = self.0.clone();
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                let Some(workspace) = workspace.upgrade() else { return };
                let workspace = workspace.read(cx);
                for badge in &workspace.spinner.badges {
                    badge.paint(workspace.spinner.phase, window, cx);
                }
                #[cfg(all(test, feature = "gpui-test-support"))]
                if !workspace.spinner.badges.is_empty()
                    && workspace.spinner.painted_phase.get() != Some(workspace.spinner.phase)
                {
                    workspace.spinner.painted_phase.set(Some(workspace.spinner.phase));
                    workspace
                        .spinner
                        .painted_frames
                        .set(workspace.spinner.painted_frames.get() + 1);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Render for NebulaWorkspace {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // GPUI invalidates ancestors of a notified entity. These siblings keep
        // an animation notification from invalidating the content cache.
        let content = if window.is_a11y_active() {
            // The accessibility tree is built afresh on each frame; cached
            // scene replay does not rebuild its nodes and action listeners.
            self.spinner.content.clone().into_any_element()
        } else {
            self.spinner
                .content
                .clone()
                .cached(gpui::StyleRefinement::default().size_full())
                .into_any_element()
        };
        div().relative().size_full().child(content).child(self.spinner.layer.clone())
    }
}

impl NebulaWorkspace {
    pub(super) fn spinner(
        track: gpui::Rgba,
        head: gpui::Rgba,
        workspace: gpui::WeakEntity<Self>,
    ) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let mask = window.content_mask();
                // Hidden hover lanes skip paint; clipped badges do not register.
                if bounds.intersect(&mask.bounds).is_empty() {
                    return;
                }
                let side = window.pixel_snap(bounds.size.width.min(bounds.size.height));
                let origin =
                    window.pixel_snap_point(bounds.center() - gpui::point(side / 2.0, side / 2.0));
                let bounds = Bounds::new(origin, size(side, side));
                if let Err(error) = window.paint_svg(
                    bounds,
                    "icons/nebula-spinner-track.svg".into(),
                    None,
                    gpui::TransformationMatrix::unit(),
                    track.into(),
                    cx,
                ) {
                    log::warn!("cannot draw activity spinner track: {error}");
                }
                let _ = workspace.update(cx, |workspace, cx| {
                    let badge = SpinnerPaint { bounds, mask, color: head };
                    // Dragged rows paint in a deferred layer. Keep their arcs in
                    // that stacking context until the pointer is released.
                    if workspace.tab_drag.as_ref().is_some_and(|drag| drag.active) {
                        badge.paint(workspace.spinner.phase, window, cx);
                    } else {
                        workspace.spinner.badges.push(badge);
                    }
                    workspace.spinner.visible.set(true);
                    workspace.arm_activity_spinner_frame(window, cx);
                });
            },
        )
        .size(px(12.0))
    }

    pub(super) fn arm_activity_spinner_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.spinner.frame_task.is_some()
            || !self.spinner.visible.get()
            || self.spinner_offscreen(window)
        {
            return;
        }
        let executor = cx.background_executor().clone();
        let delay = self.spinner.cadence.delay(executor.now());
        self.spinner.frame_task = Some(cx.spawn_in(window, async move |workspace, cx| {
            executor.timer(delay).await;
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                if !workspace.spinner.visible.get() || workspace.spinner_offscreen(window) {
                    workspace.spinner.frame_task = None;
                    workspace.spinner.cadence = FrameCadence::default();
                    return;
                }
                let workspace = cx.weak_entity();
                window.on_next_frame(move |window, cx| {
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.spinner.frame_task = None;
                        if !workspace.spinner.visible.get() || workspace.spinner_offscreen(window) {
                            workspace.spinner.cadence = FrameCadence::default();
                            return;
                        }
                        let now = cx.background_executor().now();
                        let delta = now.saturating_duration_since(workspace.spinner.last);
                        workspace.spinner.last = now;
                        workspace.spinner.phase =
                            (workspace.spinner.phase + delta.as_secs_f32()).rem_euclid(1.0);
                        workspace.spinner.cadence.presented(now);
                        if workspace.tab_drag.as_ref().is_some_and(|drag| drag.active) {
                            workspace.spinner.content.update(cx, |_, cx| cx.notify());
                        } else {
                            workspace.spinner.layer.update(cx, |_, cx| cx.notify());
                        }
                        // Cached content does not repaint its badge anchors on
                        // animation frames, so the single window clock renews here.
                        workspace.arm_activity_spinner_frame(window, cx);
                    });
                });
            });
        }));
    }
}
