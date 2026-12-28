//! Comprehensive headless GPUI UI tests for the rfoil workstation.

use gpui::{
    px, size, AppContext as _, Bounds, Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, Point,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use gpui_component::{ActiveTheme as _, Root, ThemeMode, WindowExt as _};
use rfoil_core::{Airfoil, Scaling};
use rfoil_gui::actions::{
    OpenAirfoil, ResetPlotViews, RunSequence, SaveAirfoil, SelectTab1, SelectTab2, SelectTab3, SelectTab4, SelectTab5,
    ShowAbout, SolvePoint, StopSolve, ToggleSidebar, ToggleTheme,
};
use rfoil_gui::session::{LogKind, SolveTarget};
use rfoil_gui::views::BlQuantity;
use rfoil_gui::{init_app, MainWorkspace, Session, WorkspaceTab};

/// Tall enough to show the whole sidebar, so that all of its controls can be clicked.
const WINDOW: (f32, f32) = (1440.0, 1600.0);

struct TestHarness {
    workspace: Entity<MainWorkspace>,
    session: Entity<Session>,
    visual: VisualTestContext,
}

fn open_workstation(cx: &mut TestAppContext) -> TestHarness {
    cx.update(init_app);
    let mut workspace_slot: Option<Entity<MainWorkspace>> = None;
    let mut session_slot: Option<Entity<Session>> = None;
    let handle = cx.open_window(size(px(WINDOW.0), px(WINDOW.1)), |window, cx| {
        let session = cx.new(Session::new);
        let ws = cx.new(|cx| MainWorkspace::new(session.clone(), window, cx));
        session_slot = Some(session);
        workspace_slot = Some(ws.clone());
        Root::new(ws, window, cx)
    });
    let mut visual = VisualTestContext::from_window(handle.into(), cx);
    visual.simulate_resize(size(px(WINDOW.0), px(WINDOW.1)));
    redraw(&mut visual);
    TestHarness {
        workspace: workspace_slot.expect("workspace created"),
        session: session_slot.expect("session created"),
        visual,
    }
}

fn redraw(visual: &mut VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

fn assert_landmark(visual: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<gpui::Pixels>> {
    let bounds = visual.debug_bounds(selector);
    if cfg!(debug_assertions) {
        let b = bounds.unwrap_or_else(|| panic!("expected debug_bounds for `{selector}`"));
        assert!(
            Bounds::from_corners(Default::default(), gpui::point(px(WINDOW.0), px(WINDOW.1))).contains(&b.center()),
            "selector `{selector}` is outside the window: {b:?}"
        );
        assert!(
            b.size.width > px(0.0) && b.size.height > px(0.0),
            "selector `{selector}` has non-positive size: {:?}",
            b.size
        );
    }
    bounds
}

fn click_selector(visual: &mut VisualTestContext, selector: &'static str) -> bool {
    if let Some(bounds) = assert_landmark(visual, selector) {
        visual.simulate_click(bounds.center(), Modifiers::none());
        visual.run_until_parked();
        redraw(visual);
        true
    } else {
        false
    }
}

fn dispatch_on_workspace<A: gpui::Action>(h: &mut TestHarness, action: A) {
    let focus = h.workspace.read_with(&h.visual, |ws, cx| ws.focus_handle(cx));
    h.visual.update(|window, cx| {
        focus.dispatch_action(&action, window, cx);
    });
    h.visual.run_until_parked();
    redraw(&mut h.visual);
}

#[test]
fn widget_icons_are_bundled() {
    use gpui::AssetSource as _;
    for icon in ["check", "chevron-down", "close"] {
        let path = format!("icons/{icon}.svg");
        assert!(gpui_kit_assets::Assets.load(&path).unwrap().is_some_and(|svg| !svg.is_empty()), "{path}");
    }
}

#[gpui::test]
fn widgets_are_filled_with_the_theme_colors(cx: &mut TestAppContext) {
    cx.update(init_app);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        cx.update(|cx| {
            rfoil_gui::theme::apply_mode(mode, None, cx);
            let theme = cx.theme();
            // a checked box is filled with the one and ticked in the other
            assert_eq!(theme.tokens.primary.color, rfoil_gui::theme::palette(cx).accent);
            assert_ne!(theme.tokens.primary.color, theme.primary_foreground);
        });
    }
}

#[gpui::test]
fn mounts_workstation_landmarks(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::Pressure);
    assert!(h.workspace.read_with(&h.visual, |ws, _| ws.sidebar_open()));

    for landmark in ["top-bar", "sidebar-pane", "content-pane", "status-bar", "plot-cp", "plot-cp-geom"] {
        assert_landmark(&mut h.visual, landmark);
    }
}

#[gpui::test]
fn switches_tabs_via_clicks_and_actions(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);

    let click_cases = [
        ("tab-bl", WorkspaceTab::BoundaryLayer),
        ("tab-polars", WorkspaceTab::Polars),
        ("tab-geometry", WorkspaceTab::Geometry),
        ("tab-log", WorkspaceTab::Log),
        ("tab-pressure", WorkspaceTab::Pressure),
    ];
    for (selector, expected) in click_cases {
        if click_selector(&mut h.visual, selector) {
            assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), expected);
        }
    }

    dispatch_on_workspace(&mut h, SelectTab2);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::BoundaryLayer);
    assert_landmark(&mut h.visual, "plot-bl");

    dispatch_on_workspace(&mut h, SelectTab3);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::Polars);
    assert_landmark(&mut h.visual, "plot-polar-cd-cl");
    assert_landmark(&mut h.visual, "plot-polar-alpha-cl");
    assert_landmark(&mut h.visual, "plot-polar-alpha-cm");
    assert_landmark(&mut h.visual, "plot-polar-xtr-cl");

    dispatch_on_workspace(&mut h, SelectTab4);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::Geometry);
    assert_landmark(&mut h.visual, "plot-geometry");

    dispatch_on_workspace(&mut h, SelectTab5);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::Log);
    assert_landmark(&mut h.visual, "btn-clear-log");

    dispatch_on_workspace(&mut h, SelectTab1);
    assert_eq!(h.workspace.read_with(&h.visual, |ws, _| ws.active_tab()), WorkspaceTab::Pressure);
}

#[gpui::test]
fn airfoil_presets_naca_input_validation_and_repanel(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let panel = h.workspace.read_with(&h.visual, |ws, _| ws.airfoil_panel().clone());

    if !click_selector(&mut h.visual, "preset-0012") {
        panel.update(&mut h.visual, |p, cx| p.load_preset("0012", cx));
        redraw(&mut h.visual);
    }
    let (name, camber) = h.session.read_with(&h.visual, |s, _| (s.airfoil().name.clone(), s.shape().camber));
    assert_eq!(name, "NACA 0012");
    assert!(camber.abs() < 1.0e-3, "expected symmetric camber, got {camber}");

    let naca_input = panel.read_with(&h.visual, |p, _| p.naca_input().clone());
    h.visual.update(|window, cx| {
        naca_input.update(cx, |s, cx| s.set_value("4412", window, cx));
    });
    if !click_selector(&mut h.visual, "btn-generate-naca") {
        panel.update(&mut h.visual, |p, cx| p.generate_naca(cx));
        redraw(&mut h.visual);
    }
    let (name, camber) = h.session.read_with(&h.visual, |s, _| (s.airfoil().name.clone(), s.shape().camber));
    assert_eq!(name, "NACA 4412");
    assert!((camber - 0.04).abs() < 0.005, "expected ~4% camber, got {camber}");

    // Invalid NACA leaves current airfoil intact and records an error log entry.
    h.visual.update(|window, cx| {
        naca_input.update(cx, |s, cx| s.set_value("99999", window, cx));
    });
    panel.update(&mut h.visual, |p, cx| p.generate_naca(cx));
    redraw(&mut h.visual);
    let (name, has_error) = h
        .session
        .read_with(&h.visual, |s, _| (s.airfoil().name.clone(), s.logs().iter().any(|l| l.text.contains("Error"))));
    assert_eq!(name, "NACA 4412");
    assert!(has_error);

    // Repaneling updates node count.
    let nodes_input = panel.read_with(&h.visual, |p, _| p.nodes_input().clone());
    h.visual.update(|window, cx| {
        nodes_input.update(cx, |s, cx| s.set_value("120", window, cx));
    });
    if !click_selector(&mut h.visual, "btn-repanel") {
        h.visual.update(|window, cx| {
            panel.update(cx, |p, cx| p.apply_paneling(window, cx));
        });
        redraw(&mut h.visual);
    }
    let node_count = h.session.read_with(&h.visual, |s, _| s.panels().0.len());
    assert_eq!(node_count, 120);
}

#[gpui::test]
fn flap_deflections_get_their_own_polars(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let panel = h.workspace.read_with(&h.visual, |ws, _| ws.airfoil_panel().clone());
    let deflection_input = panel.read_with(&h.visual, |p, _| p.deflection_input().clone());
    let clean = h.session.read_with(&h.visual, |s, _| s.airfoil().y.clone());

    let mut lift = Vec::new();
    for deflection in ["0", "5", "10"] {
        h.visual.update(|window, cx| {
            deflection_input.update(cx, |s, cx| s.set_value(deflection, window, cx));
        });
        if !click_selector(&mut h.visual, "btn-set-flap") {
            h.visual.update(|window, cx| panel.update(cx, |p, cx| p.apply_flap(window, cx)));
        }
        dispatch_on_workspace(&mut h, SolvePoint);
        lift.push(h.session.read_with(&h.visual, |s, _| s.last().unwrap().point.cl));
    }
    assert!(lift[0] < lift[1] && lift[1] < lift[2], "lift must grow with deflection: {lift:?}");

    let polars: Vec<(String, usize)> =
        h.session.read_with(&h.visual, |s, _| s.polars().iter().map(|p| (p.airfoil.clone(), p.len())).collect());
    assert_eq!(polars.len(), 3);
    assert_eq!(polars[0], ("NACA 2412".to_string(), 1));
    // the second flap replaces the first instead of deflecting it further
    assert!(polars[1].0.starts_with("NACA 2412 flap 5deg (0.75, ") && polars[1].1 == 1, "{polars:?}");
    assert!(polars[2].0.starts_with("NACA 2412 flap 10deg (0.75, ") && polars[2].1 == 1, "{polars:?}");

    h.session.update(&mut h.visual, |s, cx| s.set_flap(0.75, 0.5, 0.0, cx)).unwrap();
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.airfoil().y.clone()), clean);
}

#[gpui::test]
fn opens_and_saves_airfoil_via_platform_prompts(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let dir = tempfile::tempdir().unwrap();
    let in_path = dir.path().join("custom_foil.dat");
    let out_path = dir.path().join("saved_foil.dat");
    let sample_dat = Airfoil::naca("0012").unwrap().to_dat().replace("NACA 0012", "Custom Test Foil");
    std::fs::write(&in_path, sample_dat).unwrap();

    dispatch_on_workspace(&mut h, OpenAirfoil);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response({
        let p = in_path.clone();
        move |_| Some(vec![p.clone()])
    });
    h.visual.run_until_parked();
    redraw(&mut h.visual);
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.airfoil().name.clone()), "Custom Test Foil");

    dispatch_on_workspace(&mut h, SaveAirfoil);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection({
        let out = out_path.clone();
        move |_| Some(out.clone())
    });
    h.visual.run_until_parked();
    redraw(&mut h.visual);

    let saved = std::fs::read_to_string(&out_path).unwrap();
    let parsed = Airfoil::parse(&saved).unwrap();
    assert_eq!(parsed.name, "Custom Test Foil");
    assert!(parsed.x.len() > 20);
}

#[gpui::test]
fn conditions_panel_updates_viscous_scaling_and_resets_bl(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let cond = h.workspace.read_with(&h.visual, |ws, _| ws.conditions_panel().clone());

    h.visual.update(|window, cx| {
        cond.update(cx, |c, cx| c.set_viscous(false, window, cx));
    });
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.settings().reynolds), 0.0);

    h.visual.update(|window, cx| {
        cond.update(cx, |c, cx| c.set_viscous(true, window, cx));
    });
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.settings().reynolds), 1.0e6);

    let (re_in, mach_in, ncrit_in) =
        cond.read_with(&h.visual, |c, _| (c.reynolds_input().clone(), c.mach_input().clone(), c.ncrit_input().clone()));
    h.visual.update(|window, cx| {
        re_in.update(cx, |s, cx| s.set_value("5e5", window, cx));
        mach_in.update(cx, |s, cx| s.set_value("0.25", window, cx));
        ncrit_in.update(cx, |s, cx| s.set_value("7.5", window, cx));
        cond.update(cx, |c, cx| c.set_scaling(Scaling::FixedLift, window, cx));
    });
    redraw(&mut h.visual);

    let settings = h.session.read_with(&h.visual, |s, _| s.settings().clone());
    assert!((settings.reynolds - 5.0e5).abs() < 1.0);
    assert!((settings.mach - 0.25).abs() < 1.0e-6);
    assert!((settings.ncrit - 7.5).abs() < 1.0e-6);
    assert_eq!(settings.scaling, Scaling::FixedLift);

    if !click_selector(&mut h.visual, "btn-reset-bl") {
        h.session.update(&mut h.visual, |s, cx| s.reset_boundary_layer(cx));
    }
    assert!(h.session.read_with(&h.visual, |s, _| s.logs().iter().any(|l| l.text.contains("re-initialised"))));
}

#[gpui::test]
fn solves_viscous_alpha_cl_mode_and_inviscid_point(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);

    // 1. Viscous solve at alpha = 4.0° on default NACA 2412 (Re = 1e6).
    dispatch_on_workspace(&mut h, SolvePoint);
    let sol = h.session.read_with(&h.visual, |s, _| s.last().cloned()).expect("solution present");
    assert!(sol.point.converged);
    assert!(sol.point.viscous);
    assert!((sol.point.alpha - 4.0).abs() < 1.0e-6);
    assert!(sol.point.cl > 0.5 && sol.point.cl < 0.8, "cl={}", sol.point.cl);
    assert!(sol.point.cd > 0.004 && sol.point.cd < 0.02, "cd={}", sol.point.cd);
    assert!(sol.boundary_layer.is_some());
    assert!(!sol.wake_x.is_empty());

    let cp_series =
        h.workspace.read_with(&h.visual, |ws, cx| ws.pressure_view().read(cx).cp_plot().read(cx).model().series.len());
    assert!(cp_series >= 3, "expected inviscid, upper, lower Cp curves");
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.polars().len()), 1);

    // 2. Switch to Lift CL mode and solve target CL = 0.50.
    let analysis_panel = h.workspace.read_with(&h.visual, |ws, _| ws.analysis_panel().clone());
    if !click_selector(&mut h.visual, "btn-mode-cl") {
        h.visual.update(|window, cx| {
            analysis_panel.update(cx, |p, cx| p.set_mode(SolveTarget::Cl, window, cx));
        });
        redraw(&mut h.visual);
    }
    assert_eq!(analysis_panel.read_with(&h.visual, |p, _| p.mode()), SolveTarget::Cl);
    assert_eq!(analysis_panel.read_with(&h.visual, |p, cx| p.value_input().read(cx).value().to_string()), "0.50");

    dispatch_on_workspace(&mut h, SolvePoint);
    let cl_sol = h.session.read_with(&h.visual, |s, _| s.last().cloned()).expect("CL solution present");
    assert!(cl_sol.point.converged);
    assert!((cl_sol.point.cl - 0.5).abs() < 1.0e-3, "got cl={}", cl_sol.point.cl);

    // 3. Switch to inviscid and solve alpha = 4.0°.
    let cond = h.workspace.read_with(&h.visual, |ws, _| ws.conditions_panel().clone());
    h.visual.update(|window, cx| {
        cond.update(cx, |c, cx| c.set_viscous(false, window, cx));
        analysis_panel.update(cx, |p, cx| p.set_mode(SolveTarget::Alpha, window, cx));
    });
    dispatch_on_workspace(&mut h, SolvePoint);
    let inv_sol = h.session.read_with(&h.visual, |s, _| s.last().cloned()).expect("inviscid solution present");
    assert!(inv_sol.point.converged);
    assert!(!inv_sol.point.viscous);
    assert_eq!(inv_sol.point.cd, 0.0);
    assert!(inv_sol.boundary_layer.is_none());
}

#[gpui::test]
fn boundary_layer_view_switches_all_seven_quantities(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    dispatch_on_workspace(&mut h, SolvePoint);
    dispatch_on_workspace(&mut h, SelectTab2);

    let bl_view = h.workspace.read_with(&h.visual, |ws, _| ws.bl_view().clone());
    for qty in BlQuantity::ALL {
        if !click_selector(&mut h.visual, qty.debug_id()) {
            bl_view.update(&mut h.visual, |v, cx| v.set_quantity(qty, cx));
            redraw(&mut h.visual);
        }
        let (active_qty, y_label, series_count) = bl_view.read_with(&h.visual, |v, cx| {
            let model = v.plot().read(cx).model();
            (v.quantity(), model.y_label.to_string(), model.series.len())
        });
        assert_eq!(active_qty, qty);
        assert_eq!(y_label, qty.axis_label());
        assert_eq!(series_count, if qty.in_wake() { 3 } else { 2 }, "qty={qty:?}");
    }
}

#[gpui::test]
fn sequence_sweep_polar_management_visibility_and_export(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let analysis_panel = h.workspace.read_with(&h.visual, |ws, _| ws.analysis_panel().clone());
    let (start_in, end_in, step_in) = analysis_panel
        .read_with(&h.visual, |p, _| (p.start_input().clone(), p.end_input().clone(), p.step_input().clone()));

    h.visual.update(|window, cx| {
        start_in.update(cx, |s, cx| s.set_value("0.0", window, cx));
        end_in.update(cx, |s, cx| s.set_value("4.0", window, cx));
        step_in.update(cx, |s, cx| s.set_value("2.0", window, cx));
    });
    dispatch_on_workspace(&mut h, RunSequence);
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.polars()[0].len()), 3);

    // Solve at a second Reynolds number to accumulate a second polar.
    let cond = h.workspace.read_with(&h.visual, |ws, _| ws.conditions_panel().clone());
    let re_in = cond.read_with(&h.visual, |c, _| c.reynolds_input().clone());
    h.visual.update(|window, cx| {
        re_in.update(cx, |s, cx| s.set_value("2e6", window, cx));
        cond.update(cx, |c, cx| c.apply(window, cx));
    });
    dispatch_on_workspace(&mut h, SolvePoint);
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.polars().len()), 2);

    dispatch_on_workspace(&mut h, SelectTab3);
    let polar_view = h.workspace.read_with(&h.visual, |ws, _| ws.polar_view().clone());

    let visible_series_before = polar_view.read_with(&h.visual, |v, cx| v.cd_cl_plot().read(cx).model().series.len());
    polar_view.update(&mut h.visual, |v, cx| v.set_polar_visible(0, false, cx));
    let visible_series_after = polar_view.read_with(&h.visual, |v, cx| v.cd_cl_plot().read(cx).model().series.len());
    assert!(visible_series_after < visible_series_before);

    // Export selected polar to both TXT and CSV via platform save prompt.
    let dir = tempfile::tempdir().unwrap();
    let txt_path = dir.path().join("polar.txt");
    let csv_path = dir.path().join("polar.csv");

    polar_view.update(&mut h.visual, |v, cx| {
        v.select_polar(0, cx);
        v.export_selected(cx);
    });
    cx.simulate_new_path_selection({
        let p = txt_path.clone();
        move |_| Some(p.clone())
    });
    h.visual.run_until_parked();
    let txt = std::fs::read_to_string(&txt_path).unwrap();
    assert!(txt.contains("rfoil polar"));
    assert!(txt.contains("0.000"));
    assert!(txt.contains("4.000"));

    polar_view.update(&mut h.visual, |v, cx| v.export_selected(cx));
    cx.simulate_new_path_selection({
        let p = csv_path.clone();
        move |_| Some(p.clone())
    });
    h.visual.run_until_parked();
    let csv = std::fs::read_to_string(&csv_path).unwrap();
    assert!(csv.starts_with("alpha,cl,cd,cdp,cm,xtr_top,xtr_bottom\n"));
    assert_eq!(csv.lines().count(), 4);

    // Remove one polar, then clear all.
    polar_view.update(&mut h.visual, |v, cx| v.remove_selected(cx));
    redraw(&mut h.visual);
    assert_eq!(h.session.read_with(&h.visual, |s, _| s.polars().len()), 1);

    if !click_selector(&mut h.visual, "btn-polar-clear") {
        h.session.update(&mut h.visual, |s, cx| s.clear_polars(cx));
    }
    assert!(h.session.read_with(&h.visual, |s, _| s.polars().is_empty()));
}

#[gpui::test]
fn imports_polars_for_overlay(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    dispatch_on_workspace(&mut h, SolvePoint);
    dispatch_on_workspace(&mut h, SelectTab3);
    let polar_view = h.workspace.read_with(&h.visual, |ws, _| ws.polar_view().clone());
    let series =
        |h: &TestHarness| polar_view.read_with(&h.visual, |v, cx| v.cd_cl_plot().read(cx).model().series.len());
    let before = series(&h);

    let dir = tempfile::tempdir().unwrap();
    let exported = dir.path().join("computed.txt");
    h.session.update(&mut h.visual, |s, cx| s.save_polar(0, &exported, cx)).unwrap();
    // wind-tunnel drag polar without angles of attack
    let tunnel = dir.path().join("tunnel.csv");
    std::fs::write(&tunnel, "CL,CD\n0.2,0.0061\n0.6,0.0072\n").unwrap();
    let broken = dir.path().join("broken.csv");
    std::fs::write(&broken, "CL,CD\n0.2,abc\n").unwrap();

    if !click_selector(&mut h.visual, "btn-polar-import") {
        polar_view.update(&mut h.visual, |v, cx| v.import_polars(cx));
    }
    cx.simulate_path_prompt_response(move |_| Some(vec![broken.clone(), exported.clone(), tunnel.clone()]));
    h.visual.run_until_parked();
    redraw(&mut h.visual);

    let labels: Vec<String> = h.session.read_with(&h.visual, |s, _| s.polars().iter().map(|p| p.label()).collect());
    assert_eq!(labels, ["NACA 2412  Re 1M", "NACA 2412  Re 1M  [computed.txt]", "tunnel  [tunnel.csv]"]);
    assert_eq!(series(&h), before + 2);
    assert!(h.session.read_with(&h.visual, |s, _| s
        .logs()
        .iter()
        .any(|l| l.kind == LogKind::Error && l.text.contains("broken.csv") && l.text.contains("line 2"))));

    // further points go to the computed polar, not to the imported copy of it
    h.session.update(&mut h.visual, |s, cx| s.run_alpha(2.0, None, 1.0, cx));
    h.visual.run_until_parked();
    let counts: Vec<usize> = h.session.read_with(&h.visual, |s, _| s.polars().iter().map(|p| p.len()).collect());
    assert_eq!(counts, [2, 1, 2]);

    // hiding one polar leaves the others shown
    polar_view.update(&mut h.visual, |v, cx| v.set_polar_visible(1, false, cx));
    let shown: Vec<bool> = h.session.read_with(&h.visual, |s, _| s.polars().iter().map(|p| p.visible).collect());
    assert_eq!(shown, [true, false, true]);
}

#[gpui::test]
fn interactive_plot_zoom_pan_link_hover_and_reset(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    dispatch_on_workspace(&mut h, SolvePoint);

    let (cp_plot, geom_plot) = h.workspace.read_with(&h.visual, |ws, cx| {
        let pv = ws.pressure_view().read(cx);
        (pv.cp_plot().clone(), pv.geom_plot().clone())
    });

    let initial_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
    cp_plot.update(&mut h.visual, |p, cx| p.zoom_at(0.5, (0.5, 0.5), cx));
    cp_plot.update(&mut h.visual, |p, cx| p.pan_by_data(0.15, 0.0, cx));
    redraw(&mut h.visual);

    let cp_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
    let geom_x = geom_plot.read_with(&h.visual, |p, _| p.viewport().x);
    assert!(cp_x.span() < initial_x.span());
    assert!((cp_x.min - geom_x.min).abs() < 1.0e-6);
    assert!((cp_x.max - geom_x.max).abs() < 1.0e-6);

    // Simulate hovering near center of Cp plot.
    if let Some(bounds) = assert_landmark(&mut h.visual, "plot-cp") {
        let hover_pt: Point<gpui::Pixels> = bounds.center();
        h.visual.simulate_mouse_move(hover_pt, None, Modifiers::none());
        redraw(&mut h.visual);
        assert!(cp_plot.read_with(&h.visual, |p, _| p.hover_data().is_some()));
        // Also ensure mouse up doesn't panic after a drag.
        h.visual.simulate_mouse_down(hover_pt, MouseButton::Left, Modifiers::none());
        h.visual.simulate_mouse_up(hover_pt, MouseButton::Left, Modifiers::none());
    }

    dispatch_on_workspace(&mut h, ResetPlotViews);
    let reset_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
    assert!((reset_x.min - initial_x.min).abs() < 1.0e-6);
    assert!((reset_x.max - initial_x.max).abs() < 1.0e-6);
}

#[gpui::test]
fn toggles_theme_sidebar_about_dialog_and_resizes(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    assert_eq!(h.visual.read(|cx| cx.theme().mode), ThemeMode::Dark);

    dispatch_on_workspace(&mut h, ToggleTheme);
    assert_eq!(h.visual.read(|cx| cx.theme().mode), ThemeMode::Light);
    dispatch_on_workspace(&mut h, ToggleTheme);
    assert_eq!(h.visual.read(|cx| cx.theme().mode), ThemeMode::Dark);

    assert!(h.workspace.read_with(&h.visual, |ws, _| ws.sidebar_open()));
    dispatch_on_workspace(&mut h, ToggleSidebar);
    assert!(!h.workspace.read_with(&h.visual, |ws, _| ws.sidebar_open()));
    dispatch_on_workspace(&mut h, ToggleSidebar);
    assert!(h.workspace.read_with(&h.visual, |ws, _| ws.sidebar_open()));

    dispatch_on_workspace(&mut h, ShowAbout);
    let has_dialog = h.visual.update(|window, cx| window.has_active_dialog(cx));
    assert!(has_dialog);
    h.visual.update(|window, cx| window.close_all_dialogs(cx));

    for (w, ht) in [(1024.0, 680.0), (1920.0, 1080.0), (1440.0, 900.0)] {
        h.visual.simulate_resize(size(px(w), px(ht)));
        redraw(&mut h.visual);
    }
}

#[gpui::test]
fn mouse_wheel_zoom_drag_pan_and_double_click_reset(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    dispatch_on_workspace(&mut h, SolvePoint);

    let (cp_plot, geom_plot) = h.workspace.read_with(&h.visual, |ws, cx| {
        let pv = ws.pressure_view().read(cx);
        (pv.cp_plot().clone(), pv.geom_plot().clone())
    });
    let initial_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);

    if let Some(bounds) = assert_landmark(&mut h.visual, "plot-cp") {
        let center = bounds.center();
        h.visual.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Lines(gpui::point(0.0, 2.0)),
            modifiers: Modifiers::none(),
            ..Default::default()
        });
        redraw(&mut h.visual);
        let zoomed_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
        assert!(zoomed_x.span() < initial_x.span(), "expected wheel zoom to shrink X span");

        let drag_end = gpui::point(center.x + px(80.0), center.y + px(20.0));
        h.visual.simulate_mouse_down(center, MouseButton::Left, Modifiers::none());
        h.visual.simulate_mouse_move(drag_end, Some(MouseButton::Left), Modifiers::none());
        h.visual.simulate_mouse_up(drag_end, MouseButton::Left, Modifiers::none());
        redraw(&mut h.visual);
        let panned_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
        let geom_x = geom_plot.read_with(&h.visual, |p, _| p.viewport().x);
        assert!((panned_x.min - zoomed_x.min).abs() > 1.0e-5, "expected drag pan to shift X range");
        assert!((panned_x.min - geom_x.min).abs() < 1.0e-6);
        assert!((panned_x.max - geom_x.max).abs() < 1.0e-6);

        h.visual.simulate_event(MouseDownEvent {
            position: center,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        h.visual.simulate_mouse_up(center, MouseButton::Left, Modifiers::none());
        redraw(&mut h.visual);
        let reset_x = cp_plot.read_with(&h.visual, |p, _| p.viewport().x);
        assert!((reset_x.min - initial_x.min).abs() < 1.0e-6);
        assert!((reset_x.max - initial_x.max).abs() < 1.0e-6);
    }
}

#[gpui::test]
fn compressible_sonic_line_geometry_wake_and_log_clear(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    let cond = h.workspace.read_with(&h.visual, |ws, _| ws.conditions_panel().clone());
    let mach_in = cond.read_with(&h.visual, |c, _| c.mach_input().clone());
    h.visual.update(|window, cx| {
        mach_in.update(cx, |s, cx| s.set_value("0.35", window, cx));
        cond.update(cx, |c, cx| c.apply(window, cx));
    });

    dispatch_on_workspace(&mut h, SolvePoint);

    let has_sonic = h.workspace.read_with(&h.visual, |ws, cx| {
        ws.pressure_view()
            .read(cx)
            .cp_plot()
            .read(cx)
            .model()
            .reference_lines
            .iter()
            .any(|l| l.label.as_deref() == Some("Cp*"))
    });
    assert!(has_sonic, "expected Cp* sonic reference line at M = 0.35");

    dispatch_on_workspace(&mut h, SelectTab4);
    let has_wake = h.workspace.read_with(&h.visual, |ws, cx| {
        ws.geometry_view().read(cx).plot().read(cx).model().series.iter().any(|s| s.label.as_deref() == Some("wake"))
    });
    assert!(has_wake, "expected wake series in Geometry view after viscous solve");

    dispatch_on_workspace(&mut h, SelectTab5);
    assert!(h.session.read_with(&h.visual, |s, _| s.logs().iter().any(|l| l.kind == LogKind::Iteration)));

    if !click_selector(&mut h.visual, "btn-clear-log") {
        h.session.update(&mut h.visual, |s, cx| s.clear_logs(cx));
    }
    assert!(h.session.read_with(&h.visual, |s, _| s.logs().is_empty()));
}

#[gpui::test]
fn stop_solve_action_restores_idle_session(cx: &mut TestAppContext) {
    let mut h = open_workstation(cx);
    h.session.update(&mut h.visual, |s, cx| s.run_alpha(0.0, Some(6.0), 1.0, cx));
    dispatch_on_workspace(&mut h, StopSolve);
    assert!(!h.session.read_with(&h.visual, |s, _| s.busy()));

    dispatch_on_workspace(&mut h, SolvePoint);
    assert!(!h.session.read_with(&h.visual, |s, _| s.busy()));
    let sol = h.session.read_with(&h.visual, |s, _| s.last().cloned()).expect("subsequent solve succeeds");
    assert!(sol.point.converged);
}
