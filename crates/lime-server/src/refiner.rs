use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use lime_protocol::Segment;

use crate::converter::Converter;

/// 1 つの読みを 1 つの表記に直す、状態を持つエンジン。同時には 1 つの呼び出ししか受けられない。
pub trait Refiner: Send + 'static {
    /// 変換できなかったときは `None`。
    fn refine(&mut self, kana: &str) -> Option<String>;
}

/// `Refiner` を 1 つだけ持ち、変換を直列に流す。
///
/// 読み込みが終わる前と、変換できなかった打鍵では、かなをそのまま 1 文節で返す。
/// 入力を止めないことを、変換の質より優先するため。
pub struct RefinerConverter<R> {
    refiner: OnceLock<Mutex<R>>,
}

impl<R> Default for RefinerConverter<R> {
    fn default() -> Self {
        Self {
            refiner: OnceLock::new(),
        }
    }
}

impl<R: Refiner> RefinerConverter<R> {
    /// 以後の変換から `refiner` を使う。すでに入っているときは何もしない。
    pub fn install(&self, refiner: R) {
        let _ = self.refiner.set(Mutex::new(refiner));
    }

    pub fn is_ready(&self) -> bool {
        self.refiner.get().is_some()
    }
}

impl<R: Refiner> Converter for RefinerConverter<R> {
    fn convert(&self, kana: &str) -> Vec<Segment> {
        self.convert_unless_stale(kana, &AtomicBool::new(false))
            .unwrap_or_else(|| vec![segment(kana, kana)])
    }

    fn convert_unless_stale(&self, kana: &str, stale: &AtomicBool) -> Option<Vec<Segment>> {
        let unchanged = || Some(vec![segment(kana, kana)]);
        let Some(refiner) = self.refiner.get().filter(|_| !kana.is_empty()) else {
            return unchanged();
        };
        // 他の変換を待っている間に古くなった要求は、ここで捨てる。
        let Ok(mut refiner) = refiner.lock() else {
            // 変換中に panic したエンジンは状態が壊れているかもしれないので、二度と使わない。
            return unchanged();
        };
        if stale.load(Ordering::Acquire) {
            return None;
        }
        match refiner.refine(kana).filter(|surface| !surface.is_empty()) {
            Some(surface) => Some(vec![segment(kana, &surface)]),
            None => unchanged(),
        }
    }
}

fn segment(reading: &str, surface: &str) -> Segment {
    Segment {
        reading: reading.to_owned(),
        surface: surface.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    /// 読みの末尾に「!」を足す。呼ばれた読みを共有の記録に残す。
    struct Marking {
        calls: Arc<Mutex<Vec<String>>>,
        delay: Duration,
        fail: bool,
    }

    impl Refiner for Marking {
        fn refine(&mut self, kana: &str) -> Option<String> {
            self.calls.lock().unwrap().push(kana.to_owned());
            thread::sleep(self.delay);
            (!self.fail).then(|| format!("{kana}!"))
        }
    }

    fn marking(delay: Duration, fail: bool) -> (Marking, Arc<Mutex<Vec<String>>>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let refiner = Marking {
            calls: Arc::clone(&calls),
            delay,
            fail,
        };
        (refiner, calls)
    }

    #[test]
    fn before_a_refiner_is_installed_the_kana_comes_back_unchanged() {
        let converter = RefinerConverter::<Marking>::default();

        assert_eq!(converter.convert("かな"), vec![segment("かな", "かな")]);
        assert!(!converter.is_ready());
    }

    #[test]
    fn an_installed_refiner_supplies_the_surface() {
        let converter = RefinerConverter::default();
        converter.install(marking(Duration::ZERO, false).0);

        assert_eq!(converter.convert("かな"), vec![segment("かな", "かな!")]);
        assert!(converter.is_ready());
    }

    #[test]
    fn a_failed_conversion_falls_back_to_the_kana() {
        let converter = RefinerConverter::default();
        converter.install(marking(Duration::ZERO, true).0);

        assert_eq!(converter.convert("かな"), vec![segment("かな", "かな")]);
    }

    #[test]
    fn empty_kana_never_reaches_the_refiner() {
        let converter = RefinerConverter::default();
        let (refiner, calls) = marking(Duration::ZERO, false);
        converter.install(refiner);

        assert_eq!(converter.convert(""), vec![segment("", "")]);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_request_marked_stale_before_it_starts_is_not_converted() {
        let converter = RefinerConverter::default();
        let (refiner, calls) = marking(Duration::ZERO, false);
        converter.install(refiner);

        let answer = converter.convert_unless_stale("かな", &AtomicBool::new(true));

        assert_eq!(answer, None);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_request_that_goes_stale_while_queued_is_dropped_and_newer_ones_still_run() {
        let converter = Arc::new(RefinerConverter::default());
        let (refiner, calls) = marking(Duration::from_millis(200), false);
        converter.install(refiner);
        let stale_second = Arc::new(AtomicBool::new(false));

        let spawn = |kana: &'static str, stale: Arc<AtomicBool>| {
            let converter = Arc::clone(&converter);
            thread::spawn(move || converter.convert_unless_stale(kana, &stale))
        };
        let first = spawn("いち", Arc::new(AtomicBool::new(false)));
        thread::sleep(Duration::from_millis(50));
        let second = spawn("に", Arc::clone(&stale_second));
        thread::sleep(Duration::from_millis(50));
        stale_second.store(true, Ordering::Release);
        let third = spawn("さん", Arc::new(AtomicBool::new(false)));

        assert!(first.join().unwrap().is_some());
        assert_eq!(second.join().unwrap(), None);
        assert!(third.join().unwrap().is_some());
        assert_eq!(*calls.lock().unwrap(), vec!["いち", "さん"]);
    }
}
