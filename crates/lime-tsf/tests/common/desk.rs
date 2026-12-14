//! A text service wired to the real Text Services Framework without registering
//! anything: a thread manager of its own, a document whose text lives in memory, and
//! the service object activated and fed keys by direct calls.

use std::rc::Rc;
use std::sync::Arc;

use lime_core::dict::{ConnectionMatrix, Dictionary, PosKind, WordEntry, build};
use lime_core::{NoLearning, Session};
use lime_tsf::service::LimeTextService;
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::TextServices::{
    CLSID_TF_ThreadMgr, GUID_COMPARTMENT_KEYBOARD_DISABLED, ITfCompartmentMgr, ITfContext,
    ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfTextInputProcessorEx, ITfThreadMgr,
    TF_ANCHOR_END, TF_ES_READ, TF_ES_SYNC,
};
use windows::core::{Error, IUnknown, Interface, Result, implement};

use super::key_host::{AdvisedSink, KeyHost};
use super::text_store::{Document, Sta, TextStore};

pub const VK_BACK: u32 = 0x08;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SPACE: u32 = 0x20;

const NOUN: u16 = 1;

/// 今日 is the dictionary's conversion of きょう; 京 and 教 are the other spellings the
/// candidate list offers, and the ones a neural answer can switch to.
pub fn session() -> Session {
    let word = |reading, surface, cost| WordEntry {
        reading,
        surface,
        left_id: NOUN,
        right_id: NOUN,
        cost,
    };
    let entries = [
        word("きょう", "今日", 100),
        word("きょう", "京", 200),
        word("きょう", "教", 300),
    ];
    let matrix = ConnectionMatrix {
        size: 2,
        costs: vec![0; 4],
    };
    let bytes = build(&entries, &matrix, NOUN, &[PosKind::Independent; 2]).expect("dictionary");
    let dictionary = Dictionary::from_bytes(bytes).expect("dictionary opens");
    Session::new(Arc::new(dictionary), Arc::new(NoLearning))
}

pub struct Desk {
    pub doc: Rc<Document>,
    pub context: ITfContext,
    pub service: ITfTextInputProcessorEx,
    host: ITfThreadMgr,
    advised: AdvisedSink,
    thread_mgr: ITfThreadMgr,
    tid: u32,
    _doc_mgr: ITfDocumentMgr,
}

impl Desk {
    /// `None` when this machine cannot give a thread manager: the caller skips, and
    /// the reason is said on stderr so a skipped run is not mistaken for a passed one.
    pub fn open(session: Session, pipe_name: &str) -> Option<Self> {
        // SAFETY: first COM call on this thread; paired with `CoUninitialize` in `Drop`.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok() {
            eprintln!("skipped: CoInitializeEx failed: {e}");
            return None;
        }
        match Self::build(session, pipe_name) {
            Ok(desk) => Some(desk),
            Err((step, e)) => {
                eprintln!("skipped: {step} failed: {e}");
                // SAFETY: balances the successful `CoInitializeEx` above.
                unsafe { CoUninitialize() };
                None
            }
        }
    }

    fn build(
        session: Session,
        pipe_name: &str,
    ) -> std::result::Result<Self, (&'static str, Error)> {
        fn at<T>(
            step: &'static str,
            result: Result<T>,
        ) -> std::result::Result<T, (&'static str, Error)> {
            result.map_err(|e| (step, e))
        }
        // SAFETY: plain COM calls on interfaces this function owns.
        unsafe {
            let thread_mgr: ITfThreadMgr = at(
                "CoCreateInstance(CLSID_TF_ThreadMgr)",
                CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER),
            )?;
            let tid = at("ITfThreadMgr::Activate", thread_mgr.Activate())?;
            let doc_mgr = at("CreateDocumentMgr", thread_mgr.CreateDocumentMgr())?;
            let doc = Rc::new(Document::default());
            let store: IUnknown = TextStore::new(Rc::clone(&doc)).into();
            let (mut context, mut cookie) = (None, 0);
            at(
                "ITfDocumentMgr::CreateContext",
                doc_mgr.CreateContext(tid, 0, &store, &mut context, &mut cookie),
            )?;
            let context = context.ok_or(("CreateContext returned no context", E_POINTER.into()))?;
            at("ITfDocumentMgr::Push", doc_mgr.Push(&context))?;
            at("ITfThreadMgr::SetFocus", thread_mgr.SetFocus(&doc_mgr))?;
            let service: ITfTextInputProcessorEx =
                LimeTextService::with_session(session, pipe_name.to_owned()).into();
            let advised = AdvisedSink::default();
            let host: ITfThreadMgr = KeyHost::new(Rc::clone(&advised)).into();
            at("ActivateEx", service.ActivateEx(&host, tid, 0))?;
            Ok(Self {
                doc,
                context,
                service,
                host,
                advised,
                thread_mgr,
                tid,
                _doc_mgr: doc_mgr,
            })
        }
    }

    /// The application switches the keyboard off for this field.
    pub fn disable_keyboard(&self) {
        let compartments: ITfCompartmentMgr = self.context.cast().expect("compartments");
        // SAFETY: COM calls on the live context's own compartment manager.
        unsafe {
            compartments
                .GetCompartment(&GUID_COMPARTMENT_KEYBOARD_DISABLED)
                .and_then(|c| c.SetValue(self.tid, &VARIANT::from(1i32)))
        }
        .expect("set the compartment");
    }

    /// Whether the service took the key.
    pub fn press(&self, vk: u32) -> bool {
        let sink = self
            .advised
            .borrow()
            .clone()
            .expect("the service advised its key sink");
        // SAFETY: a COM call on the service's own key sink, with our live context.
        unsafe { sink.OnKeyDown(&self.context, WPARAM(vk as usize), LPARAM(0)) }
            .expect("OnKeyDown")
            .as_bool()
    }

    /// Types lowercase romaji, which is how the keyboard sends it.
    pub fn type_romaji(&self, romaji: &str) {
        for letter in romaji.bytes() {
            assert!(
                self.press(u32::from(letter.to_ascii_uppercase())),
                "{letter}"
            );
        }
    }

    pub fn text(&self) -> String {
        self.doc.text()
    }

    /// The same text, read the way an application's other text service would: through
    /// an edit session on the context.
    pub fn text_through_tsf(&self) -> String {
        let out = Rc::new(std::cell::RefCell::new(String::new()));
        let session: ITfEditSession = ReadAll {
            context: Sta(self.context.clone()),
            out: Sta(Rc::clone(&out)),
        }
        .into();
        let flags = windows::Win32::UI::TextServices::TF_CONTEXT_EDIT_CONTEXT_FLAGS(
            TF_ES_SYNC.0 | TF_ES_READ.0,
        );
        // SAFETY: a COM call on our live context, with the client id the document was made for.
        let requested = unsafe { self.context.RequestEditSession(self.tid, &session, flags) };
        requested.expect("request").ok().expect("session ran");
        out.take()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        // SAFETY: the service was activated in `build`. A failure here is not
        // something a test could act on, and the process is about to end it.
        let _ = unsafe { self.service.Deactivate() };
        let _ = unsafe { self.thread_mgr.Deactivate() };
    }
}

#[implement(ITfEditSession, Agile = false)]
struct ReadAll {
    context: Sta<ITfContext>,
    out: Sta<Rc<std::cell::RefCell<String>>>,
}

impl ITfEditSession_Impl for ReadAll_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        // SAFETY: TSF calls inside the edit session this object implements.
        unsafe {
            let range = self.context.GetStart(ec)?;
            let end = self.context.GetEnd(ec)?;
            range.ShiftEndToRange(ec, &end, TF_ANCHOR_END)?;
            let mut buffer = [0u16; 256];
            let mut count = 0u32;
            range.GetText(ec, 0, &mut buffer, &mut count)?;
            *self.out.borrow_mut() = String::from_utf16_lossy(&buffer[..count as usize]);
        }
        Ok(())
    }
}
