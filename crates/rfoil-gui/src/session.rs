//! Application state: owns the solver, accumulated polars, logs and background jobs.
//!
//! While a solve runs, the background task owns the `Analysis` instance and sends
//! immutable messages over an `async_channel` back to the UI entity.

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gpui::{Context, EventEmitter, SharedString};
use rfoil_core::analysis::{BoundaryLayerResult, IterationInfo, SurfaceDistribution};
use rfoil_core::geometry::SectionShape;
use rfoil_core::{Airfoil, Analysis, OperatingPoint, PanelingOptions, Settings};

use crate::polar::Polar;

/// Consecutive unconverged points after which a sequence stops.
pub const FAILURE_LIMIT: usize = 4;
/// Maximum retained log lines.
const MAX_LOGS: usize = 5_000;

/// Prescribed parameter for a point or sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveTarget {
    Alpha,
    Cl,
}

/// Generates an inclusive arithmetic sequence from `start` toward `end`.
pub fn sequence(start: f64, end: f64, step: f64) -> Vec<f64> {
    if step == 0.0 || start == end {
        return vec![start];
    }
    let count = ((end - start).abs() / step.abs()).round() as usize + 1;
    if count <= 1 {
        return vec![start];
    }
    let signed_step = step.abs().copysign(end - start);
    let last = start + signed_step * (count - 1) as f64;
    (0..count).map(|i| start + (last - start) * (i as f64 / (count - 1) as f64)).collect()
}

/// Immutable geometry and settings snapshot safe to read while a job runs.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub airfoil: Airfoil,
    pub settings: Settings,
    pub paneling: PanelingOptions,
    pub panels_x: Vec<f64>,
    pub panels_y: Vec<f64>,
    pub shape: SectionShape,
}

impl Snapshot {
    pub fn of(analysis: &Analysis) -> Self {
        let p = analysis.panels();
        Self {
            airfoil: analysis.airfoil().clone(),
            settings: analysis.settings().clone(),
            paneling: analysis.paneling().clone(),
            panels_x: p.x[..p.n].to_vec(),
            panels_y: p.y[..p.n].to_vec(),
            shape: analysis.shape(),
        }
    }
}

/// Complete output of one solved operating point for plotting.
#[derive(Clone, Debug)]
pub struct Solution {
    pub point: OperatingPoint,
    pub surface: SurfaceDistribution,
    pub boundary_layer: Option<BoundaryLayerResult>,
    pub wake_x: Vec<f64>,
    pub wake_y: Vec<f64>,
}

impl Solution {
    fn capture(analysis: &Analysis, point: OperatingPoint) -> Self {
        let p = analysis.panels();
        Self {
            point,
            surface: analysis.surface(),
            boundary_layer: if point.viscous { analysis.boundary_layer() } else { None },
            wake_x: p.x[p.n..].to_vec(),
            wake_y: p.y[p.n..].to_vec(),
        }
    }
}

/// Classification of log entries for styling in the Log tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Iteration,
    Converged,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub kind: LogKind,
    pub text: SharedString,
}

/// Events emitted by [`Session`] to keep panels and plot views synchronized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    AirfoilChanged,
    SettingsChanged,
    Solved,
    PolarsChanged,
    BusyChanged(bool),
    LogChanged,
}

impl EventEmitter<SessionEvent> for Session {}

enum WorkerMessage {
    Iteration(IterationInfo),
    Solved { solution: Box<Solution>, done: usize, total: usize },
    Finished { analysis: Box<Analysis>, message: String, kind: LogKind },
    Failed { analysis: Box<Analysis>, message: String },
}

/// Central UI session owning the solver, polars, logs and active job state.
pub struct Session {
    analysis: Option<Analysis>,
    snapshot: Snapshot,
    /// The loaded airfoil before any flap deflection.
    unflapped: Airfoil,
    polars: Vec<Polar>,
    last: Option<Solution>,
    busy: bool,
    progress: Option<(usize, usize)>,
    stop_flag: Arc<AtomicBool>,
    status: SharedString,
    logs: Vec<LogEntry>,
    active_polar_index: Option<usize>,
}

impl Session {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let airfoil = Airfoil::naca("2412").expect("built-in NACA 2412 must be valid");
        let mut analysis = Analysis::new(airfoil).expect("built-in NACA 2412 must panel");
        analysis.set_settings(Settings { reynolds: 1.0e6, ..Settings::default() });
        let snapshot = Snapshot::of(&analysis);
        let welcome: SharedString =
            format!("rfoil {}: {} loaded", env!("CARGO_PKG_VERSION"), snapshot.airfoil.name).into();
        let mut session = Self {
            analysis: Some(analysis),
            unflapped: snapshot.airfoil.clone(),
            snapshot,
            polars: Vec::new(),
            last: None,
            busy: false,
            progress: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            status: welcome.clone(),
            logs: vec![LogEntry { kind: LogKind::Info, text: welcome }],
            active_polar_index: None,
        };
        session.sync_status_event(cx);
        session
    }

    fn sync_status_event(&mut self, cx: &mut Context<Self>) {
        cx.emit(SessionEvent::LogChanged);
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn airfoil(&self) -> &Airfoil {
        &self.snapshot.airfoil
    }

    pub fn settings(&self) -> &Settings {
        &self.snapshot.settings
    }

    pub fn paneling(&self) -> &PanelingOptions {
        &self.snapshot.paneling
    }

    pub fn shape(&self) -> &SectionShape {
        &self.snapshot.shape
    }

    pub fn panels(&self) -> (&[f64], &[f64]) {
        (&self.snapshot.panels_x, &self.snapshot.panels_y)
    }

    pub fn polars(&self) -> &[Polar] {
        &self.polars
    }

    pub fn last(&self) -> Option<&Solution> {
        self.last.as_ref()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn progress(&self) -> Option<(usize, usize)> {
        self.progress
    }

    pub fn status(&self) -> &SharedString {
        &self.status
    }

    pub fn logs(&self) -> &[LogEntry] {
        &self.logs
    }

    pub fn push_log(&mut self, kind: LogKind, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        if kind != LogKind::Iteration {
            self.status = text.clone();
        }
        self.logs.push(LogEntry { kind, text });
        if self.logs.len() > MAX_LOGS {
            let drain = self.logs.len() - MAX_LOGS;
            self.logs.drain(..drain);
        }
        cx.emit(SessionEvent::LogChanged);
        cx.notify();
    }

    pub fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        cx.emit(SessionEvent::LogChanged);
        cx.notify();
    }

    fn ensure_idle(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy {
            self.push_log(LogKind::Warning, "Busy: stop the running analysis first", cx);
            return false;
        }
        true
    }

    fn after_geometry_change(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(analysis) = &self.analysis {
            self.snapshot = Snapshot::of(analysis);
        }
        self.last = None;
        self.push_log(LogKind::Info, message, cx);
        cx.emit(SessionEvent::AirfoilChanged);
        cx.notify();
    }

    pub fn set_airfoil(&mut self, airfoil: Airfoil, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.ensure_idle(cx) {
            return Err("Busy: stop the running analysis first".to_string());
        }
        let message = format!("Loaded {} ({} points)", airfoil.name, airfoil.x.len());
        self.replace_geometry(airfoil.clone(), message, cx)?;
        self.unflapped = airfoil;
        Ok(())
    }

    /// Deflects a flap on the loaded airfoil, replacing any earlier flap.
    ///
    /// `hinge_height` places the hinge between the lower (0) and the upper (1)
    /// surface.  A zero deflection removes the flap.
    pub fn set_flap(
        &mut self,
        x_hinge: f64,
        hinge_height: f64,
        deflection_deg: f64,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.ensure_idle(cx) {
            return Err("Busy: stop the running analysis first".to_string());
        }
        let flapped = self
            .unflapped
            .hinge_point(x_hinge, hinge_height)
            .and_then(|(x, y)| self.unflapped.with_flap(x, y, deflection_deg))
            .map_err(|e| {
                let msg = format!("Error: {e}");
                self.push_log(LogKind::Error, msg.clone(), cx);
                msg
            })?;
        let message = format!("Set {}", flapped.name);
        self.replace_geometry(flapped, message, cx)
    }

    fn replace_geometry(&mut self, airfoil: Airfoil, message: String, cx: &mut Context<Self>) -> Result<(), String> {
        let analysis = self.analysis.as_mut().ok_or_else(|| "Analysis unavailable".to_string())?;
        analysis.set_airfoil(airfoil).map_err(|e| {
            let msg = format!("Error: {e}");
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        self.after_geometry_change(message, cx);
        Ok(())
    }

    pub fn load_naca(&mut self, designation: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let trimmed = designation.trim();
        let airfoil = Airfoil::naca(trimmed).map_err(|e| {
            let msg = format!("Error: {e}");
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        self.set_airfoil(airfoil, cx)
    }

    pub fn load_file(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        let text = fs::read_to_string(path).map_err(|e| {
            let msg = format!("Error reading {}: {e}", path.display());
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        let mut airfoil = Airfoil::parse(&text).map_err(|e| {
            let msg = format!("Error: {e}");
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        if airfoil.name == "Unnamed" {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                airfoil.name = stem.to_string();
            }
        }
        self.set_airfoil(airfoil, cx)
    }

    pub fn save_airfoil(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        let dat = self.snapshot.airfoil.to_dat();
        fs::write(path, dat).map_err(|e| {
            let msg = format!("Error saving {}: {e}", path.display());
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        self.push_log(LogKind::Info, format!("Saved coordinates to {}", path.display()), cx);
        Ok(())
    }

    pub fn set_paneling(&mut self, paneling: PanelingOptions, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.ensure_idle(cx) {
            return Err("Busy: stop the running analysis first".to_string());
        }
        let nodes = paneling.nodes;
        let analysis = self.analysis.as_mut().ok_or_else(|| "Analysis unavailable".to_string())?;
        analysis.set_paneling(paneling).map_err(|e| {
            let msg = format!("Error: {e}");
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        self.after_geometry_change(format!("Repaneled with {nodes} nodes"), cx);
        Ok(())
    }

    pub fn set_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        if !self.ensure_idle(cx) {
            return;
        }
        if let Some(analysis) = self.analysis.as_mut() {
            analysis.set_settings(settings);
            self.snapshot = Snapshot::of(analysis);
        }
        cx.emit(SessionEvent::SettingsChanged);
        cx.notify();
    }

    pub fn reset_boundary_layer(&mut self, cx: &mut Context<Self>) {
        if !self.ensure_idle(cx) {
            return;
        }
        if let Some(analysis) = self.analysis.as_mut() {
            analysis.reset_boundary_layer();
        }
        self.push_log(LogKind::Info, "Boundary layer will be re-initialised on the next point", cx);
    }

    pub fn remove_polar(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.polars.len() {
            let removed = self.polars.remove(index);
            self.active_polar_index = None;
            self.push_log(LogKind::Info, format!("Removed polar {}", removed.label()), cx);
            cx.emit(SessionEvent::PolarsChanged);
            cx.notify();
        }
    }

    pub fn clear_polars(&mut self, cx: &mut Context<Self>) {
        self.polars.clear();
        self.active_polar_index = None;
        self.push_log(LogKind::Info, "Cleared all polars", cx);
        cx.emit(SessionEvent::PolarsChanged);
        cx.notify();
    }

    pub fn load_polar(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        let polar = Polar::load(path).map_err(|e| {
            let msg = format!("Error: {}: {e}", path.display());
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        let message = format!("Imported {} ({} points)", polar.label(), polar.len());
        self.polars.push(polar);
        self.push_log(LogKind::Info, message, cx);
        cx.emit(SessionEvent::PolarsChanged);
        cx.notify();
        Ok(())
    }

    pub fn set_polar_visible(&mut self, index: usize, visible: bool, cx: &mut Context<Self>) {
        if let Some(polar) = self.polars.get_mut(index) {
            polar.visible = visible;
            cx.emit(SessionEvent::PolarsChanged);
            cx.notify();
        }
    }

    pub fn save_polar(&mut self, index: usize, path: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        let polar = self.polars.get(index).ok_or_else(|| "Selected polar does not exist".to_string())?;
        polar.save(path).map_err(|e| {
            let msg = format!("Error saving polar {}: {e}", path.display());
            self.push_log(LogKind::Error, msg.clone(), cx);
            msg
        })?;
        self.push_log(LogKind::Info, format!("Saved polar to {}", path.display()), cx);
        Ok(())
    }

    pub fn run_alpha(&mut self, start: f64, end: Option<f64>, step: f64, cx: &mut Context<Self>) {
        let values = match end {
            None => vec![start],
            Some(end) => sequence(start, end, step),
        };
        self.start_job(SolveTarget::Alpha, values, cx);
    }

    pub fn run_cl(&mut self, start: f64, end: Option<f64>, step: f64, cx: &mut Context<Self>) {
        let values = match end {
            None => vec![start],
            Some(end) => sequence(start, end, step),
        };
        self.start_job(SolveTarget::Cl, values, cx);
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    fn polar_index_for(&mut self, airfoil: &str, settings: &Settings) -> usize {
        if let Some(idx) = self.polars.iter().position(|p| p.matches(airfoil, settings)) {
            idx
        } else {
            self.polars.push(Polar::for_settings(airfoil, settings));
            self.polars.len() - 1
        }
    }

    fn start_job(&mut self, target: SolveTarget, values: Vec<f64>, cx: &mut Context<Self>) {
        if !self.ensure_idle(cx) {
            return;
        }
        let Some(mut analysis) = self.analysis.take() else {
            self.push_log(LogKind::Error, "Error: solver state unavailable", cx);
            return;
        };

        let airfoil_name = self.snapshot.airfoil.name.clone();
        let settings = self.snapshot.settings.clone();
        let target_idx = self.polar_index_for(&airfoil_name, &settings);
        self.active_polar_index = Some(target_idx);
        self.busy = true;
        self.progress = None;
        self.stop_flag.store(false, Ordering::SeqCst);

        let kind_label = match target {
            SolveTarget::Alpha => "α",
            SolveTarget::Cl => "CL",
        };
        self.push_log(LogKind::Info, format!("Solving {} point(s) at prescribed {kind_label}…", values.len()), cx);
        cx.emit(SessionEvent::BusyChanged(true));
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<WorkerMessage>();
        let stop_flag = self.stop_flag.clone();
        let bg = cx.background_executor().clone();

        bg.spawn(async move {
            let total = values.len();
            let mut failures = 0usize;
            let mut converged = 0usize;

            for (idx, value) in values.into_iter().enumerate() {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let tx_iter = tx.clone();
                let result = panic::catch_unwind(AssertUnwindSafe(|| {
                    let mut on_iter = |info: &IterationInfo| {
                        let _ = tx_iter.try_send(WorkerMessage::Iteration(*info));
                    };
                    match target {
                        SolveTarget::Alpha => analysis.solve_alpha_with(value, &mut on_iter),
                        SolveTarget::Cl => analysis.solve_cl_with(value, &mut on_iter),
                    }
                }));

                match result {
                    Ok(point) => {
                        let solution = Box::new(Solution::capture(&analysis, point));
                        let _ = tx.try_send(WorkerMessage::Solved { solution, done: idx + 1, total });
                        if point.converged {
                            failures = 0;
                            converged += 1;
                        } else {
                            failures += 1;
                            if failures >= FAILURE_LIMIT {
                                let _ = tx.try_send(WorkerMessage::Finished {
                                    analysis: Box::new(analysis),
                                    message: format!("Stopped after {failures} unconverged points"),
                                    kind: LogKind::Warning,
                                });
                                return;
                            }
                        }
                    }
                    Err(payload) => {
                        analysis.reset_boundary_layer();
                        let reason = payload
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| payload.downcast_ref::<&str>().copied())
                            .unwrap_or("unknown solver panic");
                        let _ = tx.try_send(WorkerMessage::Failed {
                            analysis: Box::new(analysis),
                            message: format!("Error: solver failure: {reason}"),
                        });
                        return;
                    }
                }
            }

            let verb = if stop_flag.load(Ordering::SeqCst) { "Stopped" } else { "Done" };
            let _ = tx.try_send(WorkerMessage::Finished {
                analysis: Box::new(analysis),
                message: format!("{verb}: {converged} converged point(s)"),
                kind: LogKind::Info,
            });
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                let keep_going = this
                    .update(cx, |session, cx| {
                        session.handle_worker_message(msg, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_worker_message(&mut self, msg: WorkerMessage, cx: &mut Context<Self>) {
        match msg {
            WorkerMessage::Iteration(step) => {
                let line = format!(
                    "  {:3}  rms {:9.3e}  max {:10.3e}  rlx {:5.3}   α {:7.3}  CL {:7.4}  CD {:8.5}",
                    step.iteration, step.rms, step.max, step.relaxation, step.alpha, step.cl, step.cd
                );
                self.push_log(LogKind::Iteration, line, cx);
            }
            WorkerMessage::Solved { solution, done, total } => {
                let point = solution.point;
                self.last = Some(*solution);
                self.progress = Some((done, total));
                if point.converged {
                    if let Some(idx) = self.active_polar_index {
                        if let Some(polar) = self.polars.get_mut(idx) {
                            polar.add(point);
                            cx.emit(SessionEvent::PolarsChanged);
                        }
                    }
                    let drag = if point.viscous { format!("  CD {:.5}", point.cd) } else { String::new() };
                    self.push_log(
                        LogKind::Converged,
                        format!("α {:.3}°  CL {:.4}{drag}  CM {:.4}  (converged)", point.alpha, point.cl, point.cm),
                        cx,
                    );
                } else {
                    let drag = if point.viscous { format!("  CD {:.5}", point.cd) } else { String::new() };
                    self.push_log(
                        LogKind::Warning,
                        format!(
                            "α {:.3}°  CL {:.4}{drag}  CM {:.4}  (NOT converged, rms {:.1e})",
                            point.alpha, point.cl, point.cm, point.rms_change
                        ),
                        cx,
                    );
                }
                cx.emit(SessionEvent::Solved);
                cx.notify();
            }
            WorkerMessage::Finished { analysis, message, kind } => {
                self.snapshot = Snapshot::of(&analysis);
                self.analysis = Some(*analysis);
                self.busy = false;
                self.progress = None;
                self.push_log(kind, message, cx);
                cx.emit(SessionEvent::BusyChanged(false));
                cx.notify();
            }
            WorkerMessage::Failed { analysis, message } => {
                self.snapshot = Snapshot::of(&analysis);
                self.analysis = Some(*analysis);
                self.busy = false;
                self.progress = None;
                self.push_log(LogKind::Error, message, cx);
                cx.emit(SessionEvent::BusyChanged(false));
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_matches_inclusive_range() {
        let s = sequence(-4.0, 4.0, 2.0);
        assert_eq!(s, vec![-4.0, -2.0, 0.0, 2.0, 4.0]);

        let rev = sequence(2.0, -2.0, 2.0);
        assert_eq!(rev, vec![2.0, 0.0, -2.0]);

        assert_eq!(sequence(4.0, 4.0, 1.0), vec![4.0]);
        assert_eq!(sequence(4.0, 10.0, 0.0), vec![4.0]);
    }
}
