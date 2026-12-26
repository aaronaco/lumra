//! What is playing, from the list Windows keeps for the media keys: any player or browser tab that shows up there.
//! Windows can take a while to answer, so every look runs on a thread of its own and comes back as a message.
use std::sync::Mutex;
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        System::{Com::*, SystemInformation::GetSystemTimeAsFileTime},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::*,
};

/// Side of the cover picture in pixels.
pub const COVER: u32 = 128;

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub at: f64, // seconds, at the moment this was read
    pub length: f64,
    pub back: bool, // there is a previous one
    pub next: bool,
    pub cover: Vec<u8>, // COVER x COVER pixels, or empty
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Back,
    Toggle,
    Next,
}

struct Hub {
    manager: Manager,
    current: Option<(Session, i64, i64)>, // with the numbers of our two listeners
}

static HUB: Mutex<Option<Hub>> = Mutex::new(None);

fn tell(main: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(main as *mut _)), crate::MEDIA, WPARAM(0), LPARAM(0)) };
}

/// The session the media keys go to, or the one of a certain program.
fn choose(m: &Manager, only: &str) -> Result<Session> {
    if only.is_empty() {
        return m.GetCurrentSession();
    }
    let all = m.GetSessions()?;
    for s in &all {
        if s.SourceAppUserModelId()?.to_string().to_lowercase().contains(only) {
            return Ok(s);
        }
    }
    Err(E_FAIL.into())
}

impl Hub {
    fn new(main: isize) -> Result<Self> {
        let manager = Manager::RequestAsync()?.join()?;
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            tell(main);
            Ok(())
        }))?;
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            tell(main);
            Ok(())
        }))?;
        Ok(Self { manager, current: None })
    }

    /// Listens to the current session and to no other.
    fn session(&mut self, main: isize, only: &str) -> Option<Session> {
        let now = choose(&self.manager, only).ok();
        if now == self.current.as_ref().map(|c| c.0.clone()) {
            return now;
        }
        if let Some((s, a, b)) = self.current.take() {
            let _ = s.RemovePlaybackInfoChanged(a);
            let _ = s.RemoveMediaPropertiesChanged(b);
        }
        let s = now?;
        let a = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            tell(main);
            Ok(())
        }));
        let b = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            tell(main);
            Ok(())
        }));
        self.current = Some((s.clone(), a.unwrap_or_default(), b.unwrap_or_default()));
        Some(s)
    }
}

/// The middle square of a picture, as large as we need it.
fn square(bytes: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let p = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        p.GetSize(&mut w, &mut h)?;
        let n = w.min(h);
        if n == 0 || w.max(h) > 8192 {
            return Err(E_FAIL.into());
        }
        let c = f.CreateBitmapClipper()?;
        c.Initialize(&p, &WICRect { X: ((w - n) / 2) as i32, Y: ((h - n) / 2) as i32, Width: n as i32, Height: n as i32 })?;
        let z = f.CreateBitmapScaler()?;
        z.Initialize(&c, COVER, COVER, WICBitmapInterpolationModeFant)?;
        let v = f.CreateFormatConverter()?;
        v.Initialize(&z, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0; (COVER * COVER * 4) as usize];
        v.CopyPixels(std::ptr::null(), COVER * 4, &mut px)?;
        Ok(px)
    }
}

fn read(s: &Session) -> Result<Song> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let mut v = Song {
        title: p.Title()?.to_string(),
        artist: p.Artist()?.to_string(),
        app: s.SourceAppUserModelId()?.to_string(),
        playing: i.PlaybackStatus()? == Status::Playing,
        back: c.IsPreviousEnabled()?,
        next: c.IsNextEnabled()?,
        ..Default::default()
    };
    if let Ok(t) = s.GetTimelineProperties() {
        let sec = |d: Result<windows::Foundation::TimeSpan>| d.map_or(0.0, |d| d.Duration as f64 / 1e7);
        v.length = sec(t.EndTime()) - sec(t.StartTime());
        v.at = sec(t.Position()) - sec(t.StartTime());
        let now = unsafe { GetSystemTimeAsFileTime() };
        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
        let then = t.LastUpdatedTime().map_or(0, |t| t.UniversalTime);
        // Players only say now and then where they are. Some never do, and leave a date long ago.
        if v.playing && then > 0 && now > then && now - then < 864_000_000_000 {
            v.at += (now - then) as f64 / 1e7;
        }
        v.at = v.at.clamp(0.0, v.length.max(0.0));
    }
    let cover = || -> Result<Vec<u8>> {
        let r = p.Thumbnail()?.OpenReadAsync()?.join()?;
        let n = r.Size()?.min(8 << 20) as u32;
        let d = DataReader::CreateDataReader(&r.GetInputStreamAt(0)?)?;
        let n = d.LoadAsync(n)?.join()?;
        let mut b = vec![0; n as usize];
        d.ReadBytes(&mut b)?;
        square(&b)
    };
    v.cover = cover().unwrap_or_default();
    Ok(v)
}

/// Presses a button of the player if asked to, then sends what is playing to `main`. `only` limits it to one program.
pub fn ask(main: HWND, only: String, press: Option<Press>) {
    let main = main.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let song = {
            let mut hub = HUB.lock().unwrap_or_else(|e| e.into_inner());
            if hub.is_none() {
                *hub = Hub::new(main).ok();
            }
            hub.as_mut().and_then(|h| h.session(main, &only))
        };
        if let (Some(s), Some(p)) = (&song, press) {
            let _ = match p {
                Press::Back => s.TrySkipPreviousAsync(),
                Press::Toggle => s.TryTogglePlayPauseAsync(),
                Press::Next => s.TrySkipNextAsync(),
            }
            .and_then(|a| a.join());
        }
        let song: Option<Song> = song.and_then(|s| read(&s).ok()).filter(|s| !s.title.is_empty());
        let p = Box::into_raw(Box::new(song));
        if PostMessageW(Some(HWND(main as *mut _)), crate::MEDIA, WPARAM(1), LPARAM(p as isize)).is_err() {
            drop(Box::from_raw(p));
        }
        // No CoUninitialize: the listeners live as long as the program.
    });
}
