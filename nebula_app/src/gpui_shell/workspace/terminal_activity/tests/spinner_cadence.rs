use super::*;

fn advance_without_paint(cx: &mut VisualTestContext, elapsed: Duration) -> usize {
    cx.executor().advance_clock(elapsed);
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

#[gpui::test]
fn visible_spinner_waits_before_requesting_another_screen_frame(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner_phase);

    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(16)), 0);
    assert_eq!(workspace.read_with(&window, |workspace, _| workspace.spinner_phase), phase);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(18)), 1);
    assert_ne!(workspace.read_with(&window, |workspace, _| workspace.spinner_phase), phase);
}

#[gpui::test]
fn many_badges_and_unrelated_redraws_share_one_spinner_deadline(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1; 4], cx);
    assert_spinner_running(&workspace, &mut window);

    for _ in 0..3 {
        workspace.update(&mut window, |_, cx| cx.notify());
        draw(&mut window);
        assert_eq!(advance_without_paint(&mut window, Duration::from_millis(10)), 0);
    }
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(4)), 1);
    draw(&mut window);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(16)), 0);
}

#[gpui::test]
fn hiding_window_during_spinner_delay_leaves_no_frame_demand(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner_phase);
    workspace.update(&mut window, |workspace, _| workspace.window_hidden = true);

    assert_eq!(advance_without_paint(&mut window, Duration::from_secs(1)), 0);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.spinner_phase, phase);
        assert!(workspace.spinner_frame_task.is_none());
    });
    workspace.update(&mut window, |workspace, cx| {
        workspace.window_hidden = false;
        cx.notify();
    });
    draw(&mut window);
    assert_spinner_running(&workspace, &mut window);
}

#[gpui::test]
fn delayed_spinner_frame_uses_elapsed_time_without_replaying_missed_frames(
    cx: &mut TestAppContext,
) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner_phase);

    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(500)), 1);
    workspace.read_with(&window, |workspace, _| {
        assert!((workspace.spinner_phase - (phase + 0.5).rem_euclid(1.0)).abs() < 0.0001);
    });
    draw(&mut window);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(16)), 0);
}
