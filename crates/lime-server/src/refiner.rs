use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use lime_protocol::Segment;

use crate::converter::{Converter, Outcome};

/// 1 つの読みを 1 つの表記に直す、状態を持つエンジン。同時には 1 つの呼び出ししか受けられない。
pub trait Refiner: Send + 'static {
    /// 変換できなかったときは `None`。
    fn refine(&mut self, kana: &str) -> Option<String>;
}

/// `Refiner` を 1 つだけ持ち、変換を直列に流す。
///
/// 読み込みが終わる前と、変換できなかった打鍵では、答えがないことを返す。
/// 読みをそのまま返すと、DLL が辞書の良い変換をかなで上書きしてしまう。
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
    /// 答えが出せないときは、読みをそのまま 1 文節で返す。直接呼ぶ側が何かしら表示できるように。
    fn convert(&self, kana: &str) -> Vec<Segment> {
        match self.answer(kana, &AtomicBool::new(false)) {
            Outcome::Answer(segments) => segments,
            Outcome::NoAnswer | Outcome::Stale => vec![segment(kana, kana)],
        }
    }

    fn answer(&self, kana: &str, stale: &AtomicBool) -> Outcome {
        let Some(refiner) = self.refiner.get().filter(|_| !kana.is_empty()) else {
            return Outcome::NoAnswer;
        };
        // 他の変換を待っている間に古くなった要求は、ここで捨てる。
        let Ok(mut refiner) = refiner.lock() else {
            // 変換中に panic したエンジンは状態が壊れているかもしれないので、二度と使わない。
            return Outcome::NoAnswer;
        };
        if stale.load(Ordering::Acquire) {
            return Outcome::Stale;
        }
        match refiner.refine(kana).filter(|surface| !surface.is_empty()) {
            Some(surface) => Outcome::Answer(vec![segment(kana, &surface)]),
            None => Outcome::NoAnswer,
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

    fn answered(converter: &RefinerConverter<Marking>, kana: &str) -> Outcome {
        converter.answer(kana, &AtomicBool::new(false))
    }

    #[test]
    fn before_a_refiner_is_installed_there_is_no_answer() {
        let converter = RefinerConverter::<Marking>::default();

        assert_eq!(answered(&converter, "かな"), Outcome::NoAnswer);
        assert_eq!(converter.convert("かな"), vec![segment("かな", "かな")]);
        assert!(!converter.is_ready());
    }

    #[test]
    fn an_installed_refiner_supplies_the_surface() {
        let converter = RefinerConverter::default();
        converter.install(marking(Duration::ZERO, false).0);

        assert_eq!(
            answered(&converter, "かな"),
            Outcome::Answer(vec![segment("かな", "かな!")])
        );
        assert!(converter.is_ready());
    }

    #[test]
    fn a_failed_conversion_is_no_answer_not_the_kana() {
        let converter = RefinerConverter::default();
        converter.install(marking(Duration::ZERO, true).0);

        assert_eq!(answered(&converter, "かな"), Outcome::NoAnswer);
        assert_eq!(converter.convert("かな"), vec![segment("かな", "かな")]);
    }

    #[test]
    fn an_answer_that_equals_the_kana_is_still_an_answer() {
        struct Echo;
        impl Refiner for Echo {
            fn refine(&mut self, kana: &str) -> Option<String> {
                Some(kana.to_owned())
            }
        }
        let converter = RefinerConverter::default();
        converter.install(Echo);

        assert_eq!(
            converter.answer("かな", &AtomicBool::new(false)),
            Outcome::Answer(vec![segment("かな", "かな")])
        );
    }

    #[test]
    fn empty_kana_never_reaches_the_refiner() {
        let converter = RefinerConverter::default();
        let (refiner, calls) = marking(Duration::ZERO, false);
        converter.install(refiner);

        assert_eq!(answered(&converter, ""), Outcome::NoAnswer);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_request_marked_stale_before_it_starts_is_not_converted() {
        let converter = RefinerConverter::default();
        let (refiner, calls) = marking(Duration::ZERO, false);
        converter.install(refiner);

        let outcome = converter.answer("かな", &AtomicBool::new(true));

        assert_eq!(outcome, Outcome::Stale);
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
            thread::spawn(move || converter.answer(kana, &stale))
        };
        let first = spawn("いち", Arc::new(AtomicBool::new(false)));
        thread::sleep(Duration::from_millis(50));
        let second = spawn("に", Arc::clone(&stale_second));
        thread::sleep(Duration::from_millis(50));
        stale_second.store(true, Ordering::Release);
        let third = spawn("さん", Arc::new(AtomicBool::new(false)));

        assert!(matches!(first.join().unwrap(), Outcome::Answer(_)));
        assert_eq!(second.join().unwrap(), Outcome::Stale);
        assert!(matches!(third.join().unwrap(), Outcome::Answer(_)));
        assert_eq!(*calls.lock().unwrap(), vec!["いち", "さん"]);
    }
}
