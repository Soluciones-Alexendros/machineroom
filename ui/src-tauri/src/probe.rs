//! Planificador de comprobaciones: barato por defecto.
//!
//! - cada `tick` (5 s) se barre `/proc` y se reclasifica con los últimos informes;
//! - cada `fast_every` (60 s) se ejecuta `mr doctor --fast`;
//! - cada `full_every` (10 min), al arrancar, al pedirlo el operador o cuando
//!   `watch.rs` ve un cambio relevante, se ejecuta `mr doctor` completo.
//!
//! Solo se avisa (`on_change`) si el snapshot cambia o tras una comprobación completa.
use crate::status::{self, Activity, Snapshot};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    pub tick: Duration,
    pub fast_every: Duration,
    pub full_every: Duration,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            tick: Duration::from_secs(5),
            fast_every: Duration::from_secs(60),
            full_every: Duration::from_secs(600),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Work {
    /// Solo `/proc`.
    Activity,
    Fast,
    Full,
}

/// Qué toca hacer ahora. Función pura: la base de los tests del planificador.
pub fn due(
    now: Instant,
    last_fast: Option<Instant>,
    last_full: Option<Instant>,
    requested: bool,
    schedule: &Schedule,
) -> Work {
    let older = |last: Option<Instant>, every: Duration| {
        last.is_none_or(|at| now.saturating_duration_since(at) >= every)
    };
    if requested || older(last_full, schedule.full_every) {
        Work::Full
    } else if older(last_fast, schedule.fast_every) {
        Work::Fast
    } else {
        Work::Activity
    }
}

/// De dónde salen los informes y la actividad; en tests se sustituye.
pub trait Source: Send + 'static {
    fn runtime(&self) -> PathBuf;
    fn full(&self, runtime: &Path) -> Value;
    fn fast(&self, runtime: &Path) -> Value;
    fn activity(&self) -> Activity;
}

/// La fuente real: `mr doctor` del runtime instalado y `/proc`.
pub struct Installed;

impl Source for Installed {
    fn runtime(&self) -> PathBuf {
        status::runtime_dir()
    }
    fn full(&self, runtime: &Path) -> Value {
        status::read_full(runtime)
    }
    fn fast(&self, runtime: &Path) -> Value {
        status::read_fast(runtime)
    }
    fn activity(&self) -> Activity {
        status::activity(Path::new("/proc"))
    }
}

#[derive(Default)]
struct State {
    snapshot: Option<Snapshot>,
    requested: bool,
    /// Hay una comprobación completa en marcha (empezó antes de lo que se pida ahora).
    full_running: bool,
    full_done: u64,
    stop: bool,
}

/// Compartido entre el hilo del planificador, los comandos y el vigilante.
#[derive(Clone, Default)]
pub struct Prober {
    inner: Arc<(Mutex<State>, Condvar)>,
}

impl Prober {
    pub fn new(cached: Option<Snapshot>) -> Self {
        let prober = Self::default();
        prober.inner.0.lock().unwrap().snapshot = cached;
        prober
    }

    /// El último snapshot conocido (cache incluida), sin esperar.
    pub fn current(&self) -> Option<Snapshot> {
        self.inner.0.lock().unwrap().snapshot.clone()
    }

    /// Pide una comprobación completa lo antes posible.
    pub fn request_full(&self) {
        let (lock, wake) = &*self.inner;
        lock.lock().unwrap().requested = true;
        wake.notify_all();
    }

    /// ¿Hay una comprobación completa pedida que aún no ha empezado?
    pub fn requested(&self) -> bool {
        self.inner.0.lock().unwrap().requested
    }

    /// Pide una comprobación completa y espera a que termine (máx. `timeout`).
    pub fn refresh_blocking(&self, timeout: Duration) -> Option<Snapshot> {
        let (lock, wake) = &*self.inner;
        let mut state = lock.lock().unwrap();
        // La que ya está en marcha puede haber leído el estado de antes.
        let target = state.full_done + 1 + u64::from(state.full_running);
        state.requested = true;
        wake.notify_all();
        let deadline = Instant::now() + timeout;
        while state.full_done < target && !state.stop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = wake.wait_timeout(state, left).unwrap().0;
        }
        state.snapshot.clone()
    }

    /// Detiene el hilo del planificador en su próxima vuelta.
    pub fn stop(&self) {
        let (lock, wake) = &*self.inner;
        lock.lock().unwrap().stop = true;
        wake.notify_all();
    }

    /// Lanza el planificador. `on_change` recibe cada snapshot nuevo.
    pub fn spawn<S, F>(
        &self,
        source: S,
        schedule: Schedule,
        on_change: F,
    ) -> std::thread::JoinHandle<()>
    where
        S: Source,
        F: Fn(&Snapshot) + Send + 'static,
    {
        let prober = self.clone();
        std::thread::spawn(move || prober.run(source, schedule, on_change))
    }

    fn run<S: Source, F: Fn(&Snapshot)>(&self, source: S, schedule: Schedule, on_change: F) {
        let (lock, wake) = &*self.inner;
        let mut report = Value::Null;
        let mut fast = Value::Null;
        let mut last_fast: Option<Instant> = None;
        let mut last_full: Option<Instant> = None;
        let mut checked_at = 0;
        let mut last_full_snapshot: Option<Snapshot> = None;
        let mut last_delta = status::Delta::default();
        loop {
            let requested = {
                let mut state = lock.lock().unwrap();
                if state.stop {
                    return;
                }
                std::mem::take(&mut state.requested)
            };
            let now = Instant::now();
            let work = due(now, last_fast, last_full, requested, &schedule);
            let runtime = source.runtime();
            if work == Work::Full {
                lock.lock().unwrap().full_running = true;
                report = source.full(&runtime);
                last_full = Some(now);
            }
            if work != Work::Activity {
                fast = source.fast(&runtime);
                last_fast = Some(now);
            }
            let mut next = status::build(&runtime, &report, &fast, &source.activity());
            if work == Work::Full {
                checked_at = next.checked_at;
                if let Some(previous) = &last_full_snapshot {
                    last_delta = status::delta(previous, &next);
                }
                last_full_snapshot = Some(next.clone());
            }
            next.checked_at = checked_at;
            next.delta = last_delta.clone();
            let notify = {
                let mut state = lock.lock().unwrap();
                let changed = state.snapshot.as_ref() != Some(&next);
                state.snapshot = Some(next.clone());
                if work == Work::Full {
                    state.full_done += 1;
                    state.full_running = false;
                }
                changed || work == Work::Full
            };
            wake.notify_all();
            if notify {
                on_change(&next);
            }
            let state = lock.lock().unwrap();
            if !state.requested && !state.stop {
                drop(wake.wait_timeout(state, schedule.tick).unwrap());
            }
        }
    }
}
