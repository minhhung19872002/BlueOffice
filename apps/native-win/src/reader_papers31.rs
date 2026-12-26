//! Printers' papers asked in the background (round 31): opening a printer's driver can take
//! seconds, and a printer that is switched off or gone may never answer, so no driver is opened
//! on the window's thread to show the Print dialog. Each question runs on its own thread; the
//! window's tick takes the answers. A printer that has not answered in ten seconds counts as
//! silent; when it does answer later, that answer is used.
use bo_ui::{Paper, PaperAnswer};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a driver may take.
const PATIENCE: Duration = Duration::from_secs(10);

type Ask = dyn Fn(&str, Option<&[u64]>) -> Option<Paper> + Send + Sync;

/// A question sent to a driver.
struct Question {
    /// Settings version it was asked for.
    version: u32,
    since: Instant,
    /// It took too long: the dialog was told.
    late: bool,
}

pub struct Papers {
    ask: Arc<Ask>,
    send: Sender<(String, u32, Option<Paper>)>,
    receive: Receiver<(String, u32, Option<Paper>)>,
    /// Papers known for the current settings of each printer.
    known: HashMap<String, Paper>,
    asked: HashMap<String, Question>,
    /// Settings version of each printer (its driver's Properties were changed).
    versions: HashMap<String, u32>,
    patience: Duration,
}

impl Papers {
    pub fn new(
        ask: impl Fn(&str, Option<&[u64]>) -> Option<Paper> + Send + Sync + 'static,
    ) -> Self {
        let (send, receive) = channel();
        Self {
            ask: Arc::new(ask),
            send,
            receive,
            known: HashMap::new(),
            asked: HashMap::new(),
            versions: HashMap::new(),
            patience: PATIENCE,
        }
    }

    /// What to show for `printer` now, asking its driver when it is not known. The dialog opens
    /// on the last known paper; a printer already being asked is not asked again.
    pub fn want(&mut self, printer: &str, devmode: Option<&[u64]>) -> PaperAnswer {
        if let Some(p) = self.known.get(printer) {
            return PaperAnswer::Known(*p);
        }
        let version = self.versions.get(printer).copied().unwrap_or(0);
        if let Some(q) = self.asked.get(printer) {
            if q.version == version {
                return if q.late {
                    PaperAnswer::Silent
                } else {
                    PaperAnswer::Asking
                };
            }
        }
        let (ask, send) = (Arc::clone(&self.ask), self.send.clone());
        let (name, settings) = (printer.to_owned(), devmode.map(<[u64]>::to_vec));
        let started = std::thread::Builder::new()
            .name("printer-paper".into())
            .spawn(move || {
                let paper = ask(&name, settings.as_deref());
                // The window may be gone by now.
                let _ = send.send((name, version, paper));
            });
        if started.is_err() {
            return PaperAnswer::Silent;
        }
        self.asked.insert(
            printer.to_owned(),
            Question {
                version,
                since: Instant::now(),
                late: false,
            },
        );
        PaperAnswer::Asking
    }

    /// The driver settings of `printer` changed: its paper is asked again, and an answer to
    /// the older question no longer counts.
    pub fn changed(&mut self, printer: &str) {
        self.known.remove(printer);
        *self.versions.entry(printer.to_owned()).or_default() += 1;
    }

    /// Answers since the last call, and printers that have become late.
    pub fn answers(&mut self) -> Vec<(String, PaperAnswer)> {
        let mut out = Vec::new();
        while let Ok((name, version, paper)) = self.receive.try_recv() {
            // Settings changed since: a newer question is, or will be, under way.
            if self.asked.get(&name).is_none_or(|q| q.version != version) {
                continue;
            }
            // A printer that failed is asked again the next time the dialog opens.
            self.asked.remove(&name);
            if self.versions.get(&name).copied().unwrap_or(0) != version {
                continue;
            }
            out.push((
                name.clone(),
                match paper {
                    Some(p) => {
                        self.known.insert(name, p);
                        PaperAnswer::Known(p)
                    }
                    None => PaperAnswer::Silent,
                },
            ));
        }
        for (name, q) in &mut self.asked {
            if !q.late && q.since.elapsed() >= self.patience {
                q.late = true;
                out.push((name.clone(), PaperAnswer::Silent));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn paper(w: f32) -> Paper {
        Paper {
            size: (w, 792.0),
            area: [18.0, 18.0, w - 36.0, 756.0],
            ..Paper::default()
        }
    }

    /// A driver that answers when told to.
    /// The questions, the way to answer them and the printers asked.
    type Slow = (Papers, Sender<Option<Paper>>, Arc<Mutex<Vec<String>>>);

    fn slow(patience: u64) -> Slow {
        let (tell, told) = channel::<Option<Paper>>();
        let told = Mutex::new(told);
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&log);
        let mut p = Papers::new(move |name, _| {
            seen.lock().expect("log").push(name.to_owned());
            told.lock().expect("driver").recv().ok().flatten()
        });
        p.patience = Duration::from_millis(patience);
        (p, tell, log)
    }

    fn wait(p: &mut Papers) -> Vec<(String, PaperAnswer)> {
        for _ in 0..500 {
            let a = p.answers();
            if !a.is_empty() {
                return a;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no answer");
    }

    #[test]
    fn a_slow_driver_does_not_hold_the_window_and_is_asked_once() {
        let (mut p, tell, log) = slow(60_000);
        assert_eq!(p.want("A", None), PaperAnswer::Asking);
        // The dialog was closed and opened again meanwhile: still one question.
        assert_eq!(p.want("A", None), PaperAnswer::Asking);
        assert_eq!(p.answers().len(), 0);
        tell.send(Some(paper(612.0))).expect("driver");
        assert_eq!(
            wait(&mut p),
            vec![("A".to_owned(), PaperAnswer::Known(paper(612.0)))]
        );
        assert_eq!(log.lock().expect("log").len(), 1);
        // Known from now on, without asking.
        assert_eq!(p.want("A", None), PaperAnswer::Known(paper(612.0)));
        assert_eq!(log.lock().expect("log").len(), 1);
    }

    #[test]
    fn a_missing_printer_is_silent_and_asked_again_the_next_time() {
        let mut p = Papers::new(|_, _| None);
        assert_eq!(p.want("Gone", None), PaperAnswer::Asking);
        assert_eq!(wait(&mut p), vec![("Gone".to_owned(), PaperAnswer::Silent)]);
        assert_eq!(p.want("Gone", None), PaperAnswer::Asking);
    }

    #[test]
    fn a_hanging_printer_is_told_once_and_may_still_answer() {
        let (mut p, tell, log) = slow(30);
        p.want("A", None);
        assert_eq!(wait(&mut p), vec![("A".to_owned(), PaperAnswer::Silent)]);
        assert_eq!(p.answers().len(), 0);
        // No second thread for a driver that hangs.
        assert_eq!(p.want("A", None), PaperAnswer::Silent);
        tell.send(Some(paper(595.0))).expect("driver");
        assert_eq!(
            wait(&mut p),
            vec![("A".to_owned(), PaperAnswer::Known(paper(595.0)))]
        );
        assert_eq!(log.lock().expect("log").len(), 1);
    }

    #[test]
    fn an_answer_for_older_driver_settings_is_ignored() {
        let (go, gate) = channel::<()>();
        let gate = Mutex::new(gate);
        let mut p = Papers::new(move |_, settings| {
            if settings.is_none() {
                let _ = gate.lock().expect("gate").recv();
                Some(paper(612.0))
            } else {
                Some(paper(842.0))
            }
        });
        p.want("A", None);
        p.changed("A");
        assert_eq!(p.want("A", Some(&[1])), PaperAnswer::Asking);
        assert_eq!(
            wait(&mut p),
            vec![("A".to_owned(), PaperAnswer::Known(paper(842.0)))]
        );
        go.send(()).expect("older question");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(p.answers().len(), 0);
        assert_eq!(p.want("A", Some(&[1])), PaperAnswer::Known(paper(842.0)));
    }
}
