// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The text service. TSF calls feed keys to the engine; after every handled key the
//! applier ([`Service::apply`]) makes the document and the popups match the engine's
//! current `Ui`: it inserts the commit text, sets the composition text to
//! `ui.composition` (starting or ending the composition as needed), and shows or hides
//! the candidate list and the toast. It reads state instead of tracking changes, so
//! running it again, or late (asynchronous edit sessions), converges to the same result.

use std::cell::{Cell, Ref, RefCell};
use std::mem::ManuallyDrop;
use std::rc::{Rc, Weak};

use cdy_bopomofo_engine::engine::{Effects, Engine, KeyResult, Ui};
use cdy_bopomofo_engine::keys::{KeyEvent, VK_NEXT, VK_PRIOR};
use windows::core::{implement, ComObject, IUnknown, IUnknownImpl, Interface, Result, BSTR, GUID};
use windows::Win32::Foundation::{
    BOOL, E_INVALIDARG, E_NOINTERFACE, FALSE, HWND, LPARAM, POINT, RECT, TRUE, WPARAM,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::TextServices::{
    ITfCompartmentMgr, ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext,
    ITfContextComposition, ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfFnConfigure,
    ITfFnConfigure_Impl, ITfFunctionProvider, ITfFunctionProvider_Impl, ITfFunction_Impl,
    ITfInsertAtSelection, ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr,
    ITfLangBarItemButton, ITfLangBarItemMgr, ITfRange, ITfSource, ITfSourceSingle,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl,
    ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    GUID_COMPARTMENT_KEYBOARD_DISABLED, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
    INSERT_TEXT_AT_SELECTION_FLAGS, TF_AE_NONE, TF_ANCHOR_END, TF_DEFAULT_SELECTION,
    TF_ES_ASYNCDONTCARE, TF_ES_READWRITE, TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
    TF_ST_CORRECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetGUIThreadInfo, GUITHREADINFO};

use crate::candidate_window::CandidateWindow;
use crate::com::{error, guard_com, info, warn, ObjectCount};
use crate::dictionary;
use crate::settings::Settings;
use crate::settings_window;
use crate::{CLSID_TEXT_SERVICE, DISPLAY_NAME};

use crate::keyboard::{read_key, LoneShift};
use crate::langbar::LangBarButton;
use crate::layout::{CandidateView, Hit, ScreenRect};
use crate::menu::{self, Command};
use crate::popup::{to_physical, DpiScope};
use crate::theme::Palette;
use crate::toast::{Notice, Toast};

/// The COM object TSF creates and activates once per thread.
#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfFunctionProvider,
    ITfFnConfigure
)]
pub struct TextService {
    service: RefCell<Option<Rc<Service>>>,
    _count: ObjectCount,
}

impl TextService {
    pub fn new() -> Self {
        Self {
            service: RefCell::new(None),
            _count: ObjectCount::new(),
        }
    }

    /// The active service, cloned out so no borrow is held while it runs.
    fn active(&self) -> Option<Rc<Service>> {
        self.service.borrow().clone()
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> Result<()> {
        self.ActivateEx(ptim, tid, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        guard_com("Deactivate", || {
            let service = self.service.borrow_mut().take();
            if let Some(service) = service {
                service.deactivate();
            }
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, ptim: Option<&ITfThreadMgr>, tid: u32, _flags: u32) -> Result<()> {
        guard_com("ActivateEx", || {
            let thread_mgr = ptim.ok_or(E_INVALIDARG)?.clone();
            let previous = self.service.borrow_mut().take();
            if let Some(previous) = previous {
                previous.deactivate();
            }
            let key_sink: ITfKeyEventSink = self.to_interface();
            let focus_sink: ITfThreadMgrEventSink = self.to_interface();
            let functions: ITfFunctionProvider = self.to_interface();
            let service = Service::activate(thread_mgr, tid, &key_sink, &focus_sink, &functions)?;
            *self.service.borrow_mut() = Some(service);
            Ok(())
        })
    }
}

/// Lets Windows Settings (the keyboard's "…" > options) and TSF ask for our settings.
impl ITfFunctionProvider_Impl for TextService_Impl {
    fn GetType(&self) -> Result<GUID> {
        Ok(CLSID_TEXT_SERVICE)
    }

    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from(DISPLAY_NAME))
    }

    fn GetFunction(&self, _group: *const GUID, riid: *const GUID) -> Result<IUnknown> {
        guard_com("GetFunction", || {
            // SAFETY: TSF passes a valid IID pointer; checked for null.
            if riid.is_null() || unsafe { *riid } != ITfFnConfigure::IID {
                return Err(E_NOINTERFACE.into());
            }
            let configure: ITfFnConfigure = self.to_interface();
            configure.cast()
        })
    }
}

impl ITfFunction_Impl for TextService_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> {
        Ok(BSTR::from(DISPLAY_NAME))
    }
}

impl ITfFnConfigure_Impl for TextService_Impl {
    fn Show(&self, _parent: HWND, _langid: u16, _profile: *const GUID) -> Result<()> {
        guard_com("Configure::Show", || {
            info("configure requested");
            settings_window::launch();
            Ok(())
        })
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        guard_com("OnSetFocus", || {
            if let (false, Some(s)) = (foreground.as_bool(), self.active()) {
                s.focus_lost();
            }
            Ok(())
        })
    }

    fn OnTestKeyDown(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        guard_com("OnTestKeyDown", || {
            let k = read_key(wparam.0, lparam.0);
            Ok(self
                .active()
                .is_some_and(|s| s.test_key_down(pic, &k))
                .into())
        })
    }

    fn OnKeyDown(&self, pic: Option<&ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        guard_com("OnKeyDown", || {
            let k = read_key(wparam.0, lparam.0);
            Ok(self.active().is_some_and(|s| s.key_down(pic, &k)).into())
        })
    }

    fn OnTestKeyUp(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        guard_com("OnTestKeyUp", || {
            let k = read_key(wparam.0, lparam.0);
            Ok(self.active().is_some_and(|s| s.test_key_up(pic, &k)).into())
        })
    }

    fn OnKeyUp(&self, pic: Option<&ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        guard_com("OnKeyUp", || {
            let k = read_key(wparam.0, lparam.0);
            Ok(self.active().is_some_and(|s| s.key_up(pic, &k)).into())
        })
    }

    fn OnPreservedKey(&self, _pic: Option<&ITfContext>, _guid: *const GUID) -> Result<BOOL> {
        Ok(FALSE)
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _dim: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _dim: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnSetFocus(
        &self,
        _focus: Option<&ITfDocumentMgr>,
        _previous: Option<&ITfDocumentMgr>,
    ) -> Result<()> {
        guard_com("ThreadMgr::OnSetFocus", || {
            if let Some(s) = self.active() {
                s.focus_lost();
            }
            Ok(())
        })
    }

    fn OnPushContext(&self, _pic: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _pic: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }
}

/// One activation of the text service on a thread. Lives in an `Rc` so the popups,
/// the language bar button and pending edit sessions can reach it.
/// Whether keys can reach the engine, and if not why. Logged when it changes (never the
/// keys themselves), to explain reports of keys typing English in the middle of 注音.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typing {
    NoDocument,
    /// The IME is switched off (`GUID_COMPARTMENT_KEYBOARD_OPENCLOSE` is 0).
    KeyboardClosed,
    /// The document refuses input methods (password fields).
    DocumentDisabled,
    On,
}

pub struct Service {
    me: Weak<Service>,
    thread_mgr: ITfThreadMgr,
    client_id: u32,
    engine: RefCell<Engine>,
    /// The dictionary the engine uses, to notice when [dictionary::shared] has a newer one.
    dict: RefCell<std::sync::Arc<cdy_bopomofo_engine::dict::CinDict>>,
    shift: Cell<LoneShift>,
    composition: RefCell<Option<ITfComposition>>,
    candidates: RefCell<Option<CandidateWindow>>,
    toast: RefCell<Option<Toast>>,
    langbar: ComObject<LangBarButton>,
    key_sink_advised: Cell<bool>,
    focus_sink_cookie: Cell<Option<u32>>,
    langbar_added: Cell<bool>,
    functions_advised: Cell<bool>,
    /// Cleared on deactivation: late edit sessions still end the composition but no
    /// longer show popups.
    active: Cell<bool>,
    /// Where the composition or caret was last seen, for when the app gives no layout.
    last_anchor: Cell<Option<ScreenRect>>,
    /// The last [`Typing`] logged.
    typing: Cell<Option<Typing>>,
}

impl Service {
    fn activate(
        thread_mgr: ITfThreadMgr,
        client_id: u32,
        key_sink: &ITfKeyEventSink,
        focus_sink: &ITfThreadMgrEventSink,
        functions: &ITfFunctionProvider,
    ) -> Result<Rc<Self>> {
        let dict = dictionary::shared();
        let engine = Engine::new(dict.clone());
        let chinese = engine.is_chinese();
        let service = Rc::new_cyclic(|me: &Weak<Service>| Service {
            me: me.clone(),
            thread_mgr,
            client_id,
            engine: RefCell::new(engine),
            dict: RefCell::new(dict),
            shift: Cell::new(LoneShift::default()),
            composition: RefCell::new(None),
            candidates: RefCell::new(None),
            toast: RefCell::new(None),
            langbar: ComObject::new(LangBarButton::new(me.clone(), chinese)),
            key_sink_advised: Cell::new(false),
            focus_sink_cookie: Cell::new(None),
            langbar_added: Cell::new(false),
            functions_advised: Cell::new(false),
            active: Cell::new(true),
            last_anchor: Cell::new(None),
            typing: Cell::new(None),
        });
        // SAFETY: COM calls on the thread manager TSF handed us.
        let keys = unsafe {
            service
                .thread_mgr
                .cast::<ITfKeystrokeMgr>()
                .and_then(|k| k.AdviseKeyEventSink(client_id, key_sink, TRUE))
        };
        if let Err(e) = keys {
            service.deactivate();
            return Err(e);
        }
        service.key_sink_advised.set(true);
        // Focus tracking and the taskbar button are nice to have; typing works without them.
        // SAFETY: as above.
        unsafe {
            match service
                .thread_mgr
                .cast::<ITfSource>()
                .and_then(|s| s.AdviseSink(&ITfThreadMgrEventSink::IID, focus_sink))
            {
                Ok(cookie) => service.focus_sink_cookie.set(Some(cookie)),
                Err(e) => error(&format!("thread manager sink: {e}")),
            }
            match service
                .thread_mgr
                .cast::<ITfSourceSingle>()
                .and_then(|s| s.AdviseSingleSink(client_id, &ITfFunctionProvider::IID, functions))
            {
                Ok(()) => service.functions_advised.set(true),
                Err(e) => error(&format!("function provider: {e}")),
            }
            let item: ITfLangBarItemButton = service.langbar.to_interface();
            match service
                .thread_mgr
                .cast::<ITfLangBarItemMgr>()
                .and_then(|m| m.AddItem(&item))
            {
                Ok(()) => {
                    info("activated; language bar item added");
                    service.langbar_added.set(true)
                }
                Err(e) => error(&format!("language bar item: {e}")),
            }
        }
        Ok(service)
    }

    /// Undoes [`Service::activate`]; each step runs only if it is still needed.
    fn deactivate(&self) {
        self.engine.borrow_mut().reset();
        self.active.set(false);
        if self.composition.borrow().is_some() {
            self.apply(None, Effects::default(), None);
        }
        // SAFETY: COM calls on the thread manager TSF handed us.
        unsafe {
            if self.key_sink_advised.replace(false) {
                if let Ok(k) = self.thread_mgr.cast::<ITfKeystrokeMgr>() {
                    let _ = k.UnadviseKeyEventSink(self.client_id);
                }
            }
            if let Some(cookie) = self.focus_sink_cookie.take() {
                if let Ok(s) = self.thread_mgr.cast::<ITfSource>() {
                    let _ = s.UnadviseSink(cookie);
                }
            }
            if self.functions_advised.replace(false) {
                if let Ok(s) = self.thread_mgr.cast::<ITfSourceSingle>() {
                    let _ = s.UnadviseSingleSink(self.client_id, &ITfFunctionProvider::IID);
                }
            }
            if self.langbar_added.replace(false) {
                if let Ok(m) = self.thread_mgr.cast::<ITfLangBarItemMgr>() {
                    let item: ITfLangBarItemButton = self.langbar.to_interface();
                    let _ = m.RemoveItem(&item);
                }
            }
        }
        let windows = (
            self.candidates.borrow_mut().take(),
            self.toast.borrow_mut().take(),
        );
        drop(windows);
    }

    /// Typing is off without a document, when the keyboard is closed (IME off), or when the
    /// document disables it (password fields).
    fn enabled(&self, ctx: Option<&ITfContext>) -> bool {
        let typing = match ctx {
            None => Typing::NoDocument,
            Some(_)
                if compartment(&self.thread_mgr, &GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)
                    == Some(0) =>
            {
                Typing::KeyboardClosed
            }
            Some(ctx)
                if compartment(ctx, &GUID_COMPARTMENT_KEYBOARD_DISABLED).unwrap_or(0) != 0 =>
            {
                Typing::DocumentDisabled
            }
            Some(_) => Typing::On,
        };
        let previous = self.typing.replace(Some(typing));
        if previous != Some(typing) {
            info(&format!("typing: {previous:?} -> {typing:?}"));
        }
        typing == Typing::On
    }

    fn update_shift(&self, f: impl FnOnce(&mut LoneShift) -> bool) -> bool {
        let mut shift = self.shift.get();
        let result = f(&mut shift);
        self.shift.set(shift);
        result
    }

    /// Would the key be eaten? Runs it on a copy so the answer matches [`Service::key_down`].
    fn test_key_down(&self, ctx: Option<&ITfContext>, k: &KeyEvent) -> bool {
        self.update_shift(|s| {
            s.key_down(k);
            false
        });
        if !self.enabled(ctx) {
            return false;
        }
        self.refresh_settings();
        self.engine.borrow().clone().process_key(k).is_consumed()
    }

    fn key_down(&self, ctx: Option<&ITfContext>, k: &KeyEvent) -> bool {
        self.update_shift(|s| {
            s.key_down(k);
            false
        });
        if !self.enabled(ctx) {
            return false;
        }
        self.refresh_settings();
        let before = self.engine.borrow().ui();
        let result = self.engine.borrow_mut().process_key(k);
        match result {
            KeyResult::Pass => false,
            KeyResult::Consumed(effects) => {
                // For tracking lost keystrokes: a key taken that changed nothing. Says only
                // what state it came in, never which key.
                if effects == Default::default() && self.engine.borrow().ui() == before {
                    let state = if before.show_candidates {
                        "the 候選清單 open"
                    } else if before.composition.is_empty() {
                        "nothing typed"
                    } else {
                        "a syllable half typed"
                    };
                    info(&format!("a key was ignored with {state}"));
                }
                self.apply(ctx.cloned(), effects, None);
                true
            }
        }
    }

    fn test_key_up(&self, ctx: Option<&ITfContext>, k: &KeyEvent) -> bool {
        self.enabled(ctx) && self.shift.get().is_tap(k) && Settings::load().shift_toggle
    }

    /// Picks up what the settings window saved (選字鍵, a changed order-overrides file)
    /// before a new syllable starts; never in the middle of one.
    fn refresh_settings(&self) {
        if self.engine.borrow().is_composing() {
            return;
        }
        self.engine
            .borrow_mut()
            .set_selection_keys(Settings::load().selection_keys);
        let current = dictionary::shared();
        let mut dict = self.dict.borrow_mut();
        if !std::sync::Arc::ptr_eq(&dict, &current) {
            info("dictionary reloaded");
            self.engine.borrow_mut().set_source(current.clone());
            *dict = current;
        }
    }

    fn key_up(&self, ctx: Option<&ITfContext>, k: &KeyEvent) -> bool {
        let tap = self.update_shift(|s| s.key_up(k));
        if tap && self.enabled(ctx) && Settings::load().shift_toggle {
            info("lone Shift");
            self.toggle_language(ctx.cloned());
            return true;
        }
        false
    }

    /// 中/英 switch (lone Shift or the taskbar button).
    pub fn toggle_language(&self, ctx: Option<ITfContext>) {
        let chinese = {
            let mut engine = self.engine.borrow_mut();
            engine.toggle_chinese();
            engine.is_chinese()
        };
        self.langbar.set_chinese(chinese);
        let label = if chinese { "中" } else { "英" };
        info(&format!("mode: {label}"));
        self.apply(ctx, Effects::default(), Some(Notice::Mode(label)));
    }

    /// 全形/半形 switch from the taskbar menu (Shift+Space goes through the engine).
    pub fn toggle_full_width(&self) {
        let full = {
            let mut engine = self.engine.borrow_mut();
            engine.toggle_full_width();
            engine.is_full_width()
        };
        let label = if full { "全形" } else { "半形" };
        self.apply(
            None,
            Effects::default(),
            Some(Notice::Message(label.into())),
        );
    }

    /// The right-click menu of the taskbar indicator, at `pt` (screen coordinates).
    pub fn context_menu(&self, pt: POINT) {
        let (chinese, full) = {
            let engine = self.engine.borrow();
            (engine.is_chinese(), engine.is_full_width())
        };
        match menu::show(&menu::items(chinese, full), pt) {
            Some(Command::Chinese) if !chinese => self.toggle_language(None),
            Some(Command::English) if chinese => self.toggle_language(None),
            Some(Command::FullWidth) if !full => self.toggle_full_width(),
            Some(Command::HalfWidth) if full => self.toggle_full_width(),
            Some(Command::Settings) => settings_window::launch(),
            _ => {}
        }
    }

    /// A click on the candidate list.
    fn pick(&self, hit: Hit) {
        let result = {
            let mut engine = self.engine.borrow_mut();
            match hit {
                Hit::Row(i) => engine.select(i),
                Hit::PrevPage => engine.process_key(&KeyEvent::new(VK_PRIOR, 0)),
                Hit::NextPage => engine.process_key(&KeyEvent::new(VK_NEXT, 0)),
            }
        };
        if let KeyResult::Consumed(effects) = result {
            self.apply(None, effects, None);
        }
    }

    /// The document lost focus: drop the unfinished syllable and close the popups.
    fn focus_lost(&self) {
        if self.engine.borrow().is_composing() {
            info("focus lost while composing; syllable dropped");
        }
        self.shift.set(LoneShift::default());
        self.engine.borrow_mut().reset();
        self.hide_popups();
        if self.composition.borrow().is_some() {
            self.apply(None, Effects::default(), None);
        }
    }

    /// The application ended our composition itself (e.g. the user clicked elsewhere).
    /// The application ended `ended` (not us). Only the composition being typed counts: an
    /// application can report an older one late, after we ended it ourselves on a commit
    /// and started the next one, and resetting then would drop what was typed since.
    fn composition_terminated(&self, ended: Option<&ITfComposition>) {
        let current = self.composition.borrow().clone();
        let is_current = match (ended, &current) {
            (Some(e), Some(c)) => same_object(e, c),
            // no composition given: the application ended whatever there was
            (None, _) => true,
            (Some(_), None) => false,
        };
        let typing = self.engine.borrow().is_composing();
        info(&format!(
            "composition ended by the application: current={is_current} typing={typing}"
        ));
        if !is_current {
            return;
        }
        *self.composition.borrow_mut() = None;
        self.engine.borrow_mut().reset();
        self.hide_popups();
    }

    /// Brings the document and popups in line with the engine (see the module docs).
    /// `ctx` defaults to the composition's document, then the focused one.
    fn apply(&self, ctx: Option<ITfContext>, effects: Effects, notice: Option<Notice>) {
        let notice = notice.or(effects.message.map(Notice::Message));
        let ctx = ctx
            .or_else(|| self.composition_context())
            .or_else(|| self.focused_context());
        let (Some(ctx), Some(service)) = (ctx, self.me.upgrade()) else {
            let ui = self.engine.borrow().ui();
            self.show_popups(&ui, None, notice);
            return;
        };
        let session: ITfEditSession = EditSession {
            service,
            ctx: ctx.clone(),
            commit: effects.commit,
            notice: RefCell::new(notice.clone()),
            _count: ObjectCount::new(),
        }
        .into();
        // SAFETY: COM call with our own session object.
        let requested = unsafe {
            ctx.RequestEditSession(
                self.client_id,
                &session,
                TF_ES_ASYNCDONTCARE | TF_ES_READWRITE,
            )
        };
        let refused = match requested {
            Ok(hr) if hr.is_ok() => return,
            Ok(hr) => hr.into(),
            Err(e) => e,
        };
        // The document stays as it was; at least keep the popups in step with the engine.
        warn(&format!("edit session refused: {refused}"));
        let ui = self.engine.borrow().ui();
        self.show_popups(&ui, None, notice);
    }

    /// Runs inside an edit session with cookie `ec`.
    fn edit(&self, ec: u32, ctx: &ITfContext, commit: Option<&str>, notice: Option<Notice>) {
        if let Some(text) = commit {
            if let Err(e) = self.commit_text(ec, ctx, text) {
                error(&format!("commit: {e}"));
            }
        }
        let ui = self.engine.borrow().ui();
        if let Err(e) = self.sync_composition(ec, ctx, &ui.composition) {
            error(&format!("composition: {e}"));
        }
        let anchor = self.text_rect(ec, ctx);
        self.show_popups(&ui, anchor, notice);
    }

    /// Puts `text` into the document through a composition (the current one, or a new one
    /// at the selection) and ends it. Going through a composition keeps legacy IMM32
    /// applications (via CUAS) from dropping text inserted outside one; documents that
    /// refuse compositions get a plain insert at the selection.
    fn commit_text(&self, ec: u32, ctx: &ITfContext, text: &str) -> Result<()> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let current = self.composition.borrow_mut().take();
        let composition = match current {
            Some(c) => Some(c),
            None => self.start_composition(ec, ctx).ok(),
        };
        // SAFETY: TSF calls inside an edit session with cookie `ec`.
        unsafe {
            let Some(composition) = composition else {
                let range = ctx.cast::<ITfInsertAtSelection>()?.InsertTextAtSelection(
                    ec,
                    INSERT_TEXT_AT_SELECTION_FLAGS(0),
                    &text,
                )?;
                range.Collapse(ec, TF_ANCHOR_END)?;
                return set_selection(ec, ctx, &range);
            };
            let range = composition.GetRange()?;
            range.SetText(ec, 0, &text)?;
            range.Collapse(ec, TF_ANCHOR_END)?;
            set_selection(ec, ctx, &range)?;
            composition.EndComposition(ec)
        }
    }

    /// Makes the composition show `text`: starts one if needed, ends it when `text` is empty.
    fn sync_composition(&self, ec: u32, ctx: &ITfContext, text: &str) -> Result<()> {
        let current = self.composition.borrow().clone();
        // SAFETY: TSF calls inside an edit session with cookie `ec`.
        unsafe {
            if text.is_empty() {
                if let Some(composition) = current {
                    *self.composition.borrow_mut() = None;
                    let range = composition.GetRange()?;
                    range.SetText(ec, 0, &[])?;
                    composition.EndComposition(ec)?;
                }
                return Ok(());
            }
            let composition = match current {
                Some(c) => c,
                None => {
                    let c = self.start_composition(ec, ctx)?;
                    *self.composition.borrow_mut() = Some(c.clone());
                    c
                }
            };
            let range = composition.GetRange()?;
            let text: Vec<u16> = text.encode_utf16().collect();
            range.SetText(ec, TF_ST_CORRECTION, &text)?;
            let caret = range.Clone()?;
            caret.Collapse(ec, TF_ANCHOR_END)?;
            set_selection(ec, ctx, &caret)
        }
    }

    /// Starts an empty composition at the selection.
    fn start_composition(&self, ec: u32, ctx: &ITfContext) -> Result<ITfComposition> {
        let sink: ITfCompositionSink = CompositionSink {
            service: self.me.clone(),
            _count: ObjectCount::new(),
        }
        .into();
        // SAFETY: TSF calls inside an edit session with cookie `ec`.
        unsafe {
            let range = ctx.cast::<ITfInsertAtSelection>()?.InsertTextAtSelection(
                ec,
                TF_IAS_QUERYONLY,
                &[],
            )?;
            ctx.cast::<ITfContextComposition>()?
                .StartComposition(ec, &range, &sink)
        }
    }

    /// Screen rectangle of the composition, or of the selection when not composing.
    fn text_rect(&self, ec: u32, ctx: &ITfContext) -> Option<ScreenRect> {
        let composition = self.composition.borrow().clone();
        // SAFETY: TSF calls inside an edit session with cookie `ec`.
        unsafe {
            let range = match composition {
                Some(c) => c.GetRange().ok()?,
                None => selection(ec, ctx)?,
            };
            let view = ctx.GetActiveView().ok()?;
            let mut rect = RECT::default();
            let mut clipped = BOOL(0);
            view.GetTextExt(ec, &range, &mut rect, &mut clipped).ok()?;
            if rect == RECT::default() {
                return None;
            }
            Some(to_physical(view.GetWnd().unwrap_or_default(), rect))
        }
    }

    fn show_popups(&self, ui: &Ui, anchor: Option<ScreenRect>, notice: Option<Notice>) {
        if !self.active.get() {
            return;
        }
        let anchor = anchor.or(self.last_anchor.get()).unwrap_or_else(caret_rect);
        self.last_anchor.set(Some(anchor));
        let palette = Palette::current();
        let char_size = Settings::load().char_size();
        let mut list = None;
        match CandidateView::from_ui(ui) {
            Some(view) => {
                if let Some(window) = self.candidate_window() {
                    window.show(view, anchor, palette, char_size);
                    list = window.rect();
                }
            }
            None => {
                if let Some(window) = self.candidates.borrow().as_ref() {
                    window.hide();
                }
            }
        }
        if let Some(notice) = notice {
            let below = list.map_or(anchor, |r| anchor.union(&r));
            if let Some(toast) = self.toast_window() {
                toast.show(notice, below, palette);
            }
        }
    }

    fn hide_popups(&self) {
        if let Some(window) = self.candidates.borrow().as_ref() {
            window.hide();
        }
        if let Some(toast) = self.toast.borrow().as_ref() {
            toast.hide();
        }
    }

    fn candidate_window(&self) -> Option<Ref<'_, CandidateWindow>> {
        if self.candidates.borrow().is_none() {
            let me = self.me.clone();
            let window = CandidateWindow::new(move |hit| {
                if let Some(service) = me.upgrade() {
                    service.pick(hit);
                }
            });
            match window {
                Ok(w) => *self.candidates.borrow_mut() = Some(w),
                Err(e) => {
                    error(&format!("candidate window: {e}"));
                    return None;
                }
            }
        }
        Ref::filter_map(self.candidates.borrow(), Option::as_ref).ok()
    }

    fn toast_window(&self) -> Option<Ref<'_, Toast>> {
        if self.toast.borrow().is_none() {
            match Toast::new() {
                Ok(t) => *self.toast.borrow_mut() = Some(t),
                Err(e) => {
                    error(&format!("toast window: {e}"));
                    return None;
                }
            }
        }
        Ref::filter_map(self.toast.borrow(), Option::as_ref).ok()
    }

    fn composition_context(&self) -> Option<ITfContext> {
        let composition = self.composition.borrow().clone()?;
        // SAFETY: COM calls on our live composition.
        unsafe { composition.GetRange().and_then(|r| r.GetContext()).ok() }
    }

    fn focused_context(&self) -> Option<ITfContext> {
        // SAFETY: COM calls on the thread manager.
        unsafe { self.thread_mgr.GetFocus().and_then(|d| d.GetTop()).ok() }
    }
}

/// Reads an integer compartment value of a thread manager or document.
fn compartment(owner: &impl Interface, guid: &GUID) -> Option<i32> {
    let manager: ITfCompartmentMgr = owner.cast().ok()?;
    // SAFETY: COM calls with a valid GUID.
    let value = unsafe { manager.GetCompartment(guid).and_then(|c| c.GetValue()) }.ok()?;
    i32::try_from(&value).ok()
}

/// The document's default selection.
///
/// # Safety
/// Must run inside an edit session with cookie `ec`.
unsafe fn selection(ec: u32, ctx: &ITfContext) -> Option<ITfRange> {
    let mut selection = [TF_SELECTION {
        range: ManuallyDrop::new(None),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: FALSE,
        },
    }];
    let mut fetched = 0;
    let ok = ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched);
    // Take ownership of the returned reference so it is released.
    let range = ManuallyDrop::take(&mut selection[0].range);
    ok.ok().filter(|_| fetched > 0).and(range)
}

/// Collapses the document selection to `range` (the caret after our text).
///
/// # Safety
/// Must run inside a read/write edit session with cookie `ec`.
unsafe fn set_selection(ec: u32, ctx: &ITfContext, range: &ITfRange) -> Result<()> {
    let mut selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(range.clone())),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: FALSE,
        },
    };
    let result = ctx.SetSelection(ec, std::slice::from_ref(&selection));
    ManuallyDrop::drop(&mut selection.range);
    result
}

/// Where the caret is when the application cannot say where the text is.
fn caret_rect() -> ScreenRect {
    let _dpi = DpiScope::per_monitor();
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain Win32 queries into locals.
    unsafe {
        if GetGUIThreadInfo(GetCurrentThreadId(), &mut info).is_ok() && !info.hwndCaret.is_invalid()
        {
            let r = info.rcCaret;
            let mut a = POINT {
                x: r.left,
                y: r.top,
            };
            let mut b = POINT {
                x: r.right,
                y: r.bottom,
            };
            let _ = ClientToScreen(info.hwndCaret, &mut a);
            let _ = ClientToScreen(info.hwndCaret, &mut b);
            return ScreenRect {
                left: a.x,
                top: a.y,
                right: b.x,
                bottom: b.y,
            };
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        ScreenRect {
            left: p.x,
            top: p.y,
            right: p.x,
            bottom: p.y + 20,
        }
    }
}

#[implement(ITfEditSession)]
struct EditSession {
    service: Rc<Service>,
    ctx: ITfContext,
    commit: Option<String>,
    notice: RefCell<Option<Notice>>,
    _count: ObjectCount,
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard_com("DoEditSession", || {
            let notice = self.notice.borrow_mut().take();
            self.service
                .edit(ec, &self.ctx, self.commit.as_deref(), notice);
            Ok(())
        })
    }
}

/// Whether two interface pointers are the same COM object (compared by IUnknown).
fn same_object(a: &ITfComposition, b: &ITfComposition) -> bool {
    match (a.cast::<IUnknown>(), b.cast::<IUnknown>()) {
        (Ok(a), Ok(b)) => a.as_raw() == b.as_raw(),
        _ => false,
    }
}

#[implement(ITfCompositionSink)]
struct CompositionSink {
    service: Weak<Service>,
    _count: ObjectCount,
}

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(
        &self,
        _ec: u32,
        composition: Option<&ITfComposition>,
    ) -> Result<()> {
        guard_com("OnCompositionTerminated", || {
            if let Some(service) = self.service.upgrade() {
                service.composition_terminated(composition);
            }
            Ok(())
        })
    }
}
