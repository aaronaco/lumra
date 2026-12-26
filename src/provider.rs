//! What Windows talks to: one way to sign in for the user who is already signed in.
use crate::{CLSID, PIN, log, may_try, mode, overlay, someone_is_signed_in};
use std::{
    cell::RefCell,
    sync::atomic::Ordering::SeqCst,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Security::Authentication::Identity::*,
        System::Com::*,
        UI::Shell::*,
    },
    core::*,
};

const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xda520e51_f4e9_4739_ac82_02e0a95c9030), pid: 100 }; // PKEY_Identity_QualifiedUserName
const FIELDS: [(CREDENTIAL_PROVIDER_FIELD_TYPE, &str); 2] = [(CPFT_TILE_IMAGE, "Picture"), (CPFT_LARGE_TEXT, "Mac sign-in")];

/// A string that Windows frees.
fn give(s: &str) -> Result<PWSTR> {
    unsafe { SHStrDupW(&HSTRING::from(s)) }
}

unsafe fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

/// Windows' own PIN provider, which does the real work for a PIN.
#[derive(Clone)]
struct Inner {
    provider: ICredentialProvider,
    field: u32,
}

#[derive(Default)]
struct State {
    unlock: bool, // Windows says so itself
    user: Option<(String, String)>, // id and name
    inner: Option<Inner>,
    card: Option<ICredentialProviderCredential>,
}

#[implement(ICredentialProvider, ICredentialProviderSetUserArray)]
#[derive(Default)]
pub struct Provider {
    s: RefCell<State>,
}

struct Pointer(ICredentialProviderEvents);
unsafe impl Send for Pointer {} // Microsoft's own sample calls this from another thread too

impl Provider {
    /// Every call is written down, so the log shows where it goes wrong.
    fn did<T>(&self, what: &str, r: Result<T>) -> Result<T> {
        log(format!("{what}: {}", r.as_ref().err().map_or("ok".into(), |e| format!("{:08x}", e.code().0))));
        r
    }
}

impl ICredentialProvider_Impl for Provider_Impl {
    fn SetUsageScenario(&self, why: CREDENTIAL_PROVIDER_USAGE_SCENARIO, flags: u32) -> Result<()> {
        let signed_in = someone_is_signed_in();
        log(format!("--- asked for {}, someone is signed in: {signed_in}, mode {}", why.0, mode()));
        if !(why == CPUS_UNLOCK_WORKSTATION || why == CPUS_LOGON && signed_in) || mode().is_empty() || !may_try() {
            return Err(E_NOTIMPL.into()); // Windows goes on without us
        }
        if mode() == "crash" {
            log("crashing on purpose");
            std::process::abort();
        }
        let mut s = self.s.borrow_mut();
        s.unlock = why == CPUS_UNLOCK_WORKSTATION;
        if mode() == "pin" {
            let p: Result<ICredentialProvider> = unsafe { CoCreateInstance(&PIN, None, CLSCTX_INPROC_SERVER) };
            let p = self.did("Windows' PIN part", p)?;
            self.did("  its scenario", unsafe { p.SetUsageScenario(why, flags) })?;
            s.inner = Some(Inner { provider: p, field: u32::MAX });
        }
        Ok(())
    }

    fn SetSerialization(&self, _: *const CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Advise(&self, events: Ref<ICredentialProviderEvents>, context: usize) -> Result<()> {
        let e = Pointer(events.ok()?.clone());
        if let Some(i) = &self.s.borrow().inner {
            let _ = self.did("  its events", unsafe { i.provider.Advise(&e.0, context) });
        }
        overlay::on_enter(Box::new(move || {
            let e = &e;
            log(format!("enter, asking Windows to look again: {:?}", unsafe { e.0.CredentialsChanged(context) }.map_err(|e| e.code())));
        }));
        log("our provider is listened to");
        Ok(())
    }

    fn UnAdvise(&self) -> Result<()> {
        log("our provider is let go");
        overlay::on_enter(Box::new(|| {}));
        if let Some(i) = &self.s.borrow().inner {
            let _ = unsafe { i.provider.UnAdvise() };
        }
        if !overlay::SEND.load(SeqCst) {
            overlay::hide();
        }
        Ok(())
    }

    fn GetFieldDescriptorCount(&self) -> Result<u32> {
        Ok(FIELDS.len() as u32)
    }

    fn GetFieldDescriptorAt(&self, i: u32) -> Result<*mut CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR> {
        let (kind, label) = FIELDS.get(i as usize).ok_or(E_INVALIDARG)?;
        unsafe {
            let p = CoTaskMemAlloc(size_of::<CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR>()) as *mut CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR;
            if p.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            let what = if i == 0 { CPFG_CREDENTIAL_PROVIDER_LOGO } else { CPFG_CREDENTIAL_PROVIDER_LABEL };
            p.write(CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR { dwFieldID: i, cpft: *kind, pszLabel: give(label)?, guidFieldType: what });
            Ok(p)
        }
    }

    fn GetCredentialCount(&self, count: *mut u32, first: *mut u32, now: *mut BOOL) -> Result<()> {
        let send = overlay::SEND.load(SeqCst);
        unsafe {
            // After Esc our entry has to go too: it has no box to type in, and Windows may choose it.
            *count = (self.s.borrow().user.is_some() && !overlay::AWAY.load(SeqCst)) as u32;
            *first = if send { 0 } else { u32::MAX };
            *now = send.into();
            log(format!("how many: {}, sign in now: {send}", *count));
        }
        Ok(())
    }

    fn GetCredentialAt(&self, i: u32) -> Result<ICredentialProviderCredential> {
        if i != 0 {
            return Err(E_INVALIDARG.into());
        }
        let mut s = self.s.borrow_mut();
        if s.card.is_none() {
            let (sid, name) = s.user.clone().ok_or(E_UNEXPECTED)?;
            let mut inner = None;
            if let Some(i) = s.inner.as_mut() {
                unsafe {
                    let (mut n, mut first, mut now) = (0, 0, BOOL(0));
                    let r = i.provider.GetCredentialCount(&mut n, &mut first, &mut now);
                    self.did(&format!("  it has {n}"), r)?;
                    for f in 0..i.provider.GetFieldDescriptorCount()? {
                        let d = i.provider.GetFieldDescriptorAt(f)?;
                        let (kind, label) = ((*d).cpft, take((*d).pszLabel));
                        log(format!("  field {f}: kind {} \"{label}\"", kind.0));
                        // The first one is the PIN. The later ones are for a new PIN and a new password.
                        if kind == CPFT_PASSWORD_TEXT && i.field == u32::MAX {
                            i.field = (*d).dwFieldID;
                        }
                        CoTaskMemFree(Some(d.cast()));
                    }
                    inner = Some((self.did("  its way to sign in", i.provider.GetCredentialAt(0))?, i.field));
                }
            }
            let c: ICredentialProviderCredential2 = Card { sid, name, unlock: s.unlock, inner, listener: Default::default() }.into();
            s.card = Some(c.into());
        }
        s.card.clone().ok_or(E_UNEXPECTED.into())
    }
}

impl ICredentialProviderSetUserArray_Impl for Provider_Impl {
    fn SetUserArray(&self, users: Ref<ICredentialProviderUserArray>) -> Result<()> {
        let users = users.ok()?;
        let mut s = self.s.borrow_mut();
        if let Some(i) = &s.inner {
            let r = i.provider.cast::<ICredentialProviderSetUserArray>().and_then(|a| unsafe { a.SetUserArray(users) });
            let _ = self.did("  its users", r);
        }
        unsafe {
            log(format!("users: {}", users.GetCount()?));
            if users.GetCount()? > 0 {
                let u = users.GetAt(0)?;
                s.user = Some((take(u.GetSid()?), take(u.GetStringValue(&NAME)?)));
            }
        }
        Ok(())
    }
}

/// Listens to Windows' PIN part. What it wants to show does not matter to us, except its messages.
#[implement(ICredentialProviderCredentialEvents2)]
struct Quiet(Option<ICredentialProviderCredentialEvents>);

impl ICredentialProviderCredentialEvents_Impl for Quiet_Impl {
    fn SetFieldState(&self, _: Ref<ICredentialProviderCredential>, f: u32, s: CREDENTIAL_PROVIDER_FIELD_STATE) -> Result<()> {
        log(format!("  it sets field {f} to {}", s.0));
        Ok(())
    }
    fn SetFieldInteractiveState(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: CREDENTIAL_PROVIDER_FIELD_INTERACTIVE_STATE) -> Result<()> {
        Ok(())
    }
    fn SetFieldString(&self, _: Ref<ICredentialProviderCredential>, f: u32, _: &PCWSTR) -> Result<()> {
        log(format!("  it changes the text of field {f}"));
        Ok(())
    }
    fn SetFieldCheckbox(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: BOOL, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn SetFieldBitmap(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: HBITMAP) -> Result<()> {
        Ok(())
    }
    fn SetFieldComboBoxSelectedItem(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn DeleteFieldComboBoxItem(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn AppendFieldComboBoxItem(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn SetFieldSubmitButton(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn OnCreatingWindow(&self) -> Result<HWND> {
        unsafe { self.0.as_ref().ok_or(E_UNEXPECTED)?.OnCreatingWindow() }
    }
}

/// A kind of listener that only Windows knows. Its PIN part does not work without it.
const INSIDE: GUID = GUID::from_u128(0xc4a56475_d6f5_43e3_80ae_1aa99833cc05);
thread_local! {
    /// Windows' own listener, which knows that kind.
    static WINDOWS: RefCell<Option<ICredentialProviderCredentialEvents>> = const { RefCell::new(None) };
}

/// Writes down which kinds of listener Windows' PIN part asks ours for. Only our own object is changed.
unsafe fn spy(q: &ICredentialProviderCredentialEvents2) {
    static REAL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    unsafe extern "system" fn ask(this: *mut std::ffi::c_void, iid: *const GUID, out: *mut *mut std::ffi::c_void) -> HRESULT {
        type Ask = unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT;
        unsafe {
            let mut r = std::mem::transmute::<usize, Ask>(*REAL.get().unwrap())(this, iid, out);
            let ours = r;
            if *iid == INSIDE {
                r = WINDOWS.with_borrow(|w| w.as_ref().map_or(r, |w| w.query(iid, out)));
            }
            log(format!("    it asks our listener for {:?}: {:08x}, then {:08x}", *iid, ours.0, r.0));
            r
        }
    }
    unsafe {
        let at = q.as_raw() as *mut *const usize;
        const N: usize = size_of::<ICredentialProviderCredentialEvents2_Vtbl>() / size_of::<usize>();
        let mut table = *(*at as *const [usize; N]);
        let _ = REAL.set(table[0]);
        table[0] = ask as *const () as usize;
        *at = Box::leak(Box::new(table)).as_ptr();
    }
}

impl ICredentialProviderCredentialEvents2_Impl for Quiet_Impl {
    fn BeginFieldUpdates(&self) -> Result<()> {
        Ok(())
    }
    fn EndFieldUpdates(&self) -> Result<()> {
        Ok(())
    }
    fn SetFieldOptions(&self, _: Ref<ICredentialProviderCredential>, _: u32, _: CREDENTIAL_PROVIDER_CREDENTIAL_FIELD_OPTIONS) -> Result<()> {
        Ok(())
    }
}

#[implement(ICredentialProviderCredential2)]
struct Card {
    sid: String,
    name: String,
    unlock: bool,
    inner: Option<(ICredentialProviderCredential, u32)>,
    listener: RefCell<Option<ICredentialProviderCredentialEvents>>,
}

impl ICredentialProviderCredential2_Impl for Card_Impl {
    fn GetUserSid(&self) -> Result<PWSTR> {
        give(&self.sid)
    }
}

impl ICredentialProviderCredential_Impl for Card_Impl {
    fn Advise(&self, e: Ref<ICredentialProviderCredentialEvents>) -> Result<()> {
        let e = e.cloned();
        let owner = e.as_ref().map(|e| unsafe { e.OnCreatingWindow() });
        log(format!("our way to sign in is listened to, its window: {:?}", owner.as_ref().map(|o| o.as_ref().map(|h| !h.is_invalid()).map_err(|e| e.code()))));
        if let Some((c, _)) = &self.inner {
            let q: ICredentialProviderCredentialEvents2 = Quiet(e.clone()).into(); // it wants the newer kind
            WINDOWS.replace(e.clone());
            unsafe { spy(&q) };
            log(format!("  its own: {:?}", unsafe { c.Advise(&q) }.map_err(|e| e.code())));
        }
        *self.listener.borrow_mut() = e;
        if !overlay::SEND.load(SeqCst) {
            overlay::show(owner.and_then(|o| o.ok()).unwrap_or_default());
        }
        Ok(())
    }
    fn UnAdvise(&self) -> Result<()> {
        log("our way to sign in is let go");
        self.listener.borrow_mut().take();
        WINDOWS.take();
        if let Some((c, _)) = &self.inner {
            let _ = unsafe { c.UnAdvise() };
        }
        Ok(())
    }
    fn SetSelected(&self) -> Result<BOOL> {
        log("chosen");
        if let Some((c, _)) = &self.inner {
            log(format!("  its own: {:?}", unsafe { c.SetSelected() }.map_err(|e| e.code())));
        }
        Ok(false.into())
    }
    fn SetDeselected(&self) -> Result<()> {
        log("not chosen any more");
        Ok(())
    }
    fn GetFieldState(&self, i: u32, s: *mut CREDENTIAL_PROVIDER_FIELD_STATE, a: *mut CREDENTIAL_PROVIDER_FIELD_INTERACTIVE_STATE) -> Result<()> {
        if i as usize >= FIELDS.len() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            *s = CPFS_DISPLAY_IN_BOTH;
            *a = CPFIS_NONE;
        }
        Ok(())
    }
    fn GetStringValue(&self, _: u32) -> Result<PWSTR> {
        give("Mac sign-in")
    }
    fn GetBitmapValue(&self, _: u32) -> Result<HBITMAP> {
        // One plain colour is enough for the small sign under "Sign-in options".
        let px = vec![0xff4b2a6bu32; 128 * 128];
        let b = unsafe { CreateBitmap(128, 128, 1, 32, Some(px.as_ptr().cast())) };
        if b.is_invalid() { Err(E_FAIL.into()) } else { Ok(b) }
    }
    fn GetCheckboxValue(&self, _: u32, _: *mut BOOL, _: *mut PWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetSubmitButtonValue(&self, _: u32) -> Result<u32> {
        Err(E_NOTIMPL.into())
    }
    fn GetComboBoxValueCount(&self, _: u32, _: *mut u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetComboBoxValueAt(&self, _: u32, _: u32) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
    fn SetStringValue(&self, _: u32, _: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetCheckboxValue(&self, _: u32, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetComboBoxSelectedValue(&self, _: u32, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn CommandLinkClicked(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetSerialization(&self, answer: *mut CREDENTIAL_PROVIDER_GET_SERIALIZATION_RESPONSE, out: *mut CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION, text: *mut PWSTR, icon: *mut CREDENTIAL_PROVIDER_STATUS_ICON) -> Result<()> {
        unsafe {
            *answer = CPGSR_NO_CREDENTIAL_NOT_FINISHED;
            *text = PWSTR::null();
            *icon = CPSI_NONE;
        }
        if !overlay::SEND.swap(false, SeqCst) {
            log("asked to sign in, but nothing was typed");
            return Ok(());
        }
        let mut typed = overlay::take();
        typed.push(0);
        let r = unsafe {
            match &self.inner {
                Some((c, field)) => {
                    log(format!("  its own is chosen: {:?}", c.SetSelected().map_err(|e| e.code())));
                    let a = c.SetStringValue(*field, PCWSTR(typed.as_ptr()));
                    log(format!("  the PIN part takes it: {:?}", a.as_ref().map_err(|e| e.code())));
                    let r = a.and_then(|_| c.GetSerialization(answer, out, text, icon));
                    log(format!("  and answers {}, {} bytes, for {:?}", (*answer).0, (*out).cbSerialization, (*out).clsidCredentialProvider));
                    r
                }
                None => pack(&self.name, &mut typed, self.unlock).map(|(bytes, n, package)| {
                    *out = CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION { ulAuthenticationPackage: package, clsidCredentialProvider: CLSID, cbSerialization: n, rgbSerialization: bytes };
                    *answer = CPGSR_RETURN_CREDENTIAL_FINISHED;
                }),
            }
        };
        overlay::wipe(&mut typed);
        if r.is_err() || unsafe { *answer } != CPGSR_RETURN_CREDENTIAL_FINISHED {
            overlay::note("Try again");
        }
        log(format!("handed over: {:?}", r.as_ref().map_err(|e| e.code())));
        r
    }

    fn ReportResult(&self, status: NTSTATUS, sub: NTSTATUS, text: *mut PWSTR, icon: *mut CREDENTIAL_PROVIDER_STATUS_ICON) -> Result<()> {
        log(format!("Windows says {:08x} {:08x}", status.0, sub.0));
        if let Some((c, _)) = &self.inner {
            let _ = unsafe { c.ReportResult(status, sub, text, icon) };
        }
        if status.is_ok() {
            overlay::hide();
        } else {
            overlay::note("Try again");
        }
        Ok(())
    }
}

/// The form in which Windows takes a name and a password: one block, with the places of the texts counted from its start.
unsafe fn pack(name: &str, password: &mut [u16], unlock: bool) -> Result<(*mut u8, u32, u32)> {
    unsafe {
        let mut lsa = HANDLE::default();
        LsaConnectUntrusted(&mut lsa).ok()?;
        let kind = b"Negotiate";
        let (mut package, s) = (0, LSA_STRING { Length: kind.len() as u16, MaximumLength: kind.len() as u16, Buffer: PSTR(kind.as_ptr() as *mut u8) });
        let r = LsaLookupAuthenticationPackage(lsa, &s, &mut package);
        let _ = LsaDeregisterLogonProcess(lsa);
        r.ok()?;
        let (domain, user) = name.split_once('\\').unwrap_or(("", name));
        let texts: [Vec<u16>; 2] = [domain.encode_utf16().collect(), user.encode_utf16().collect()];
        let all: [&[u16]; 3] = [&texts[0], &texts[1], &password[..password.len() - 1]];
        let head = size_of::<KERB_INTERACTIVE_UNLOCK_LOGON>();
        let size = head + all.iter().map(|t| t.len() * 2).sum::<usize>();
        let p = CoTaskMemAlloc(size) as *mut u8;
        if p.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::write_bytes(p, 0, size);
        let mut at = head;
        let mut places = all.iter().map(|t| {
            std::ptr::copy_nonoverlapping(t.as_ptr().cast::<u8>(), p.add(at), t.len() * 2);
            let s = LSA_UNICODE_STRING { Length: t.len() as u16 * 2, MaximumLength: t.len() as u16 * 2, Buffer: PWSTR(at as *mut u16) };
            at += t.len() * 2;
            s
        });
        let (d, u, w) = (places.next().unwrap(), places.next().unwrap(), places.next().unwrap());
        (*(p as *mut KERB_INTERACTIVE_UNLOCK_LOGON)).Logon = KERB_INTERACTIVE_LOGON {
            MessageType: if unlock { KerbWorkstationUnlockLogon } else { KerbInteractiveLogon },
            LogonDomainName: d,
            UserName: u,
            Password: w,
        };
        Ok((p, size as u32, package))
    }
}
