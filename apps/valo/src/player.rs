//! One decoder thread per open file. Video frames go to a queue the UI pops
//! from; audio goes to the output ring buffer.
use std::collections::VecDeque;
use std::ffi::{c_int, c_void, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use ffmpeg::format::sample::{Sample, Type as SampleType};
use ffmpeg::format::Pixel;
use ffmpeg::media::Type;
use ffmpeg::software::resampling;
use ffmpeg::{codec, frame, ChannelLayout, Dictionary, Packet, Rational};
use ffmpeg_next as ffmpeg;

use crate::audio::AudioShared;

const MAX_QUEUED_FRAMES: usize = 5;
/// While little audio is buffered, read on past [`MAX_QUEUED_FRAMES`]: some
/// files put a second or so of video before their first audio, and the clock
/// (driven by audio) would never start. Up to this many video packets wait
/// undecoded meanwhile: a decoded 1080p frame takes 8 MB.
const MAX_HELD_PACKETS: usize = 48;
/// Decoder threads at most: each one keeps a frame of its own (25 MB in 4K),
/// and one per core was up to 16 of them.
const MAX_THREADS: usize = 8;
const MAX_VIDEO_WIDTH: u32 = 1920;
/// The same on a screen with more pixels than that across.
const MAX_VIDEO_WIDTH_4K: u32 = 3840;

/// Where a video comes from.
#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    Url { url: String, auth: Option<String> },
}

impl Source {
    pub fn name(&self) -> String {
        match self {
            Source::File(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Source::Url { url, .. } => {
                crate::util::percent_decode(url.rsplit('/').next().unwrap_or(url))
            }
        }
    }
}

pub struct VFrame {
    pub t: f64,
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

pub struct Meta {
    pub duration: f64,
    pub has_audio: bool,
    /// What's in the file, for the Info panel.
    pub specs: crate::specs::Specs,
}

enum Cmd {
    Seek(f64),
}

struct Shared {
    vq: Mutex<VecDeque<VFrame>>,
    eof: AtomicBool,
    /// Reading stopped before the end: the connection was lost, or the file is damaged.
    failed: AtomicBool,
    quit: AtomicBool,
    preview: AtomicBool,
    base: AtomicU64, // f64 bits: media time at audio-clock zero
    /// The GPU device the decoder was given, if any.
    device: Mutex<Option<&'static str>>,
    /// Where the last frame was decoded: 0 none yet, 1 CPU, 2 GPU.
    decoded_on: AtomicU8,
    /// Frames are made at most this wide.
    max_w: AtomicU32,
}

impl Shared {
    fn new() -> Self {
        Self {
            vq: Mutex::new(VecDeque::new()),
            eof: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            preview: AtomicBool::new(false),
            base: AtomicU64::new(0f64.to_bits()),
            device: Mutex::new(None),
            decoded_on: AtomicU8::new(0),
            max_w: AtomicU32::new(MAX_VIDEO_WIDTH),
        }
    }
    fn base(&self) -> f64 {
        f64::from_bits(self.base.load(Relaxed))
    }
    fn set_base(&self, t: f64) {
        self.base.store(t.to_bits(), Relaxed);
    }
}

pub struct Player {
    sh: Arc<Shared>,
    audio: Arc<AudioShared>,
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
    pub meta: Meta,
    pub paused: bool,
    wall: f64, // clock for files without an audio track
    /// Hardware decoding was asked for (the setting).
    hw: bool,
}

impl Player {
    /// Blocks while the source is probed (can take a moment over the network).
    /// `hw`: decode on the GPU when it can (see hwdec.rs).
    pub fn open(src: &Source, audio: Arc<AudioShared>, hw: bool) -> Result<Self> {
        audio.reset();
        audio.set_paused(false);
        let sh = Arc::new(Shared::new());
        let (tx, rx) = mpsc::channel();
        let (mtx, mrx) = mpsc::channel();
        let (p, a, s) = (src.clone(), audio.clone(), sh.clone());
        let thread = thread::spawn(move || decode_thread(p, a, s, rx, mtx, hw));
        let meta = mrx
            .recv()
            .map_err(|_| anyhow!("decoder thread crashed"))?
            .map_err(|e| anyhow!(e))?;
        Ok(Self {
            sh,
            audio,
            tx,
            thread: Some(thread),
            meta,
            paused: false,
            wall: 0.0,
            hw,
        })
    }

    pub fn clock(&self) -> f64 {
        let t = if self.meta.has_audio {
            self.sh.base() + self.audio.played_secs()
        } else {
            self.sh.base() + self.wall
        };
        if self.meta.duration > 0.0 {
            t.min(self.meta.duration)
        } else {
            t
        }
    }

    pub fn tick(&mut self, dt: f64) {
        if !self.paused && !self.meta.has_audio {
            self.wall += dt;
        }
    }

    pub fn set_paused(&mut self, p: bool) {
        self.paused = p;
        self.audio.set_paused(p);
    }

    pub fn seek(&mut self, t: f64) {
        let t = t.max(0.0);
        self.sh.set_base(t);
        self.wall = 0.0;
        self.audio.reset();
        self.sh.vq.lock().unwrap().clear();
        self.sh.preview.store(true, Relaxed);
        self.sh.eof.store(false, Relaxed);
        self.sh.failed.store(false, Relaxed);
        let _ = self.tx.send(Cmd::Seek(t));
    }

    /// The newest frame that is due, dropping any that are already late.
    pub fn take_frame(&self) -> Option<VFrame> {
        let now = self.clock();
        let mut q = self.sh.vq.lock().unwrap();
        if self.paused {
            // after a seek while paused, show the first frame we land on
            if self.sh.preview.load(Relaxed) {
                if let Some(f) = q.pop_front() {
                    self.sh.preview.store(false, Relaxed);
                    return Some(f);
                }
            }
            return None;
        }
        self.sh.preview.store(false, Relaxed);
        let mut out = None;
        while q.front().is_some_and(|f| f.t <= now) {
            out = q.pop_front();
        }
        out
    }

    /// How the video is being decoded, for the Info panel.
    pub fn decoding(&self) -> String {
        let device = *self.sh.device.lock().unwrap();
        match (device, self.sh.decoded_on.load(Relaxed)) {
            (_, 0) => "Starting…".into(),
            (Some(d), 2) => format!("Hardware ({d})"),
            (Some(_), _) => "Software (the graphics card can't decode this video)".into(),
            (None, _) if self.hw => "Software (no hardware decoder found)".into(),
            (None, _) => "Software (hardware decoding is off)".into(),
        }
    }

    pub fn finished(&self) -> bool {
        self.sh.eof.load(Relaxed) && self.played_out()
    }

    /// The picture is this many screen pixels wide: full 4K only where it shows.
    pub fn fit(&self, px: u32) {
        let w = if px > MAX_VIDEO_WIDTH {
            MAX_VIDEO_WIDTH_4K
        } else {
            MAX_VIDEO_WIDTH
        };
        self.sh.max_w.store(w, Relaxed);
    }

    /// Playback stands still for want of data: the connection is slow, or a
    /// seek hasn't landed yet.
    pub fn starved(&self) -> bool {
        let dry = if self.meta.has_audio {
            self.audio.buffered_secs() < 0.02
        } else {
            self.sh.vq.lock().unwrap().is_empty()
        };
        dry && !self.paused && !self.sh.eof.load(Relaxed) && !self.sh.failed.load(Relaxed)
    }

    /// Reading broke off before the end, and what was read has played.
    pub fn lost(&self) -> bool {
        self.sh.failed.load(Relaxed) && self.played_out()
    }

    fn played_out(&self) -> bool {
        let q = self.sh.vq.lock().unwrap();
        q.is_empty() || (self.meta.has_audio && self.audio.buffered_secs() < 0.02)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.sh.quit.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // FFmpeg's interrupt callback keeps `sh` alive for good (see
        // `open_input`): its frames, 8 MB each, have to go here
        *self.sh.vq.lock().unwrap() = VecDeque::new();
        self.audio.reset();
    }
}

// ---------------------------------------------------------------- decoder

struct ADec {
    idx: usize,
    tb: Rational,
    dec: ffmpeg::decoder::Audio,
    rs: Option<resampling::Context>,
}

struct Decoder {
    ictx: ffmpeg::format::context::Input,
    vidx: usize,
    vtb: Rational,
    vdec: ffmpeg::decoder::Video,
    scaler: Option<Scaler>,
    audio: Option<ADec>,
    /// Video read ahead of its turn, on the way to the audio behind it.
    held: VecDeque<Packet>,
    duration: f64,
    need_base: bool,
    specs: Option<crate::specs::Specs>,
}

fn decode_thread(
    src: Source,
    audio: Arc<AudioShared>,
    sh: Arc<Shared>,
    rx: Receiver<Cmd>,
    mtx: Sender<std::result::Result<Meta, String>>,
    hw: bool,
) {
    match Decoder::open(&src, &audio, &sh, hw) {
        Err(e) => {
            let _ = mtx.send(Err(format!("{e:#}")));
        }
        Ok(mut d) => {
            let _ = mtx.send(Ok(Meta {
                duration: d.duration,
                has_audio: d.audio.is_some(),
                specs: d.specs.take().unwrap_or_default(),
            }));
            if let Err(e) = d.run(&sh, &audio, &rx) {
                eprintln!("decoder stopped: {e:#}");
                sh.failed.store(true, Relaxed);
            }
        }
    }
}

fn open_audio(ictx: &ffmpeg::format::context::Input) -> Result<Option<ADec>> {
    let Some(s) = ictx.streams().best(Type::Audio) else {
        return Ok(None);
    };
    let (idx, tb, par) = (s.index(), s.time_base(), s.parameters());
    let dec = codec::context::Context::from_parameters(par)?
        .decoder()
        .audio()?;
    Ok(Some(ADec {
        idx,
        tb,
        dec,
        rs: None,
    }))
}

/// What a scaler is made for: the source's format, size and colours, and how
/// wide the picture may be.
#[derive(Clone, Copy, PartialEq)]
struct ScaleKey {
    format: Pixel,
    w: u32,
    h: u32,
    space: c_int,
    full_range: bool,
    max_w: u32,
}

impl ScaleKey {
    fn of(f: &frame::Video, max_w: u32) -> Self {
        use ffmpeg::color::{Range, Space};
        // files often don't say; then it goes by size, as everywhere else
        let space = match f.color_space() {
            Space::BT709 => ffmpeg::sys::SWS_CS_ITU709,
            Space::BT2020NCL | Space::BT2020CL => ffmpeg::sys::SWS_CS_BT2020,
            Space::SMPTE240M => ffmpeg::sys::SWS_CS_SMPTE240M,
            Space::FCC => ffmpeg::sys::SWS_CS_FCC,
            Space::BT470BG | Space::SMPTE170M => ffmpeg::sys::SWS_CS_ITU601,
            _ if f.width() >= 1280 || f.height() > 576 => ffmpeg::sys::SWS_CS_ITU709,
            _ => ffmpeg::sys::SWS_CS_ITU601,
        };
        let full_range = f.color_range() == Range::JPEG
            || matches!(
                f.format(),
                Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P
            );
        Self {
            format: f.format(),
            w: f.width(),
            h: f.height(),
            space: space as c_int,
            full_range,
            max_w,
        }
    }
}

/// Turns decoded frames into RGBA, on a few threads: 4K is a lot for one.
struct Scaler {
    ctx: *mut ffmpeg::sys::SwsContext,
    key: ScaleKey,
    out: (u32, u32),
}

// SAFETY: only ever used by whichever thread owns it
unsafe impl Send for Scaler {}

impl Scaler {
    fn new(key: ScaleKey) -> Result<Self> {
        use ffmpeg::sys;
        let out = fit(key.w, key.h, key.max_w);
        let format = |p: Pixel| sys::AVPixelFormat::from(p) as i64;
        // SAFETY: a fresh context, its options set by name before it's
        // initialised; freed on drop, also when that fails.
        unsafe {
            let s = Self {
                ctx: sys::sws_alloc_context(),
                key,
                out,
            };
            if s.ctx.is_null() {
                bail!("no memory for the video scaler");
            }
            for (name, v) in [
                (c"srcw", i64::from(key.w)),
                (c"srch", i64::from(key.h)),
                (c"src_format", format(key.format)),
                (c"dstw", i64::from(out.0)),
                (c"dsth", i64::from(out.1)),
                (c"dst_format", format(Pixel::RGBA)),
                (c"sws_flags", sys::SwsFlags::SWS_BILINEAR as i64),
                (c"threads", 4),
            ] {
                check(sys::av_opt_set_int(s.ctx.cast(), name.as_ptr(), v, 0))?;
            }
            check(sys::sws_init_context(
                s.ctx,
                ptr::null_mut(),
                ptr::null_mut(),
            ))?;
            // left alone it takes everything for SD, and HD comes out a
            // little off; not for RGB sources, which it then refuses
            let coefs = sys::sws_getCoefficients(key.space);
            let (full, one) = (c_int::from(key.full_range), 1 << 16);
            sys::sws_setColorspaceDetails(s.ctx, coefs, full, coefs, 1, 0, one, one);
            Ok(s)
        }
    }

    fn run(&self, src: &frame::Video) -> Result<frame::Video> {
        let mut rgb = frame::Video::new(Pixel::RGBA, self.out.0, self.out.1);
        // SAFETY: both frames are live, and as the context was made for
        unsafe {
            check(ffmpeg::sys::sws_scale_frame(
                self.ctx,
                rgb.as_mut_ptr(),
                src.as_ptr(),
            ))?;
        }
        Ok(rgb)
    }
}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: ours alone, and null is fine
        unsafe { ffmpeg::sys::sws_freeContext(self.ctx) }
    }
}

fn check(code: c_int) -> Result<()> {
    if code < 0 {
        return Err(ffmpeg::Error::from(code).into());
    }
    Ok(())
}

fn fit(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    if w <= max_w {
        (w & !1, h & !1)
    } else {
        let s = max_w as f64 / w as f64;
        (max_w & !1, ((h as f64 * s) as u32) & !1)
    }
}

fn secs(pts: i64, tb: Rational) -> f64 {
    pts as f64 * tb.numerator() as f64 / tb.denominator() as f64
}

/// Whether "end of file" was really the connection breaking: demuxers report
/// both the same way, and only the I/O layer below knows which it was.
fn read_failed(ictx: &ffmpeg::format::context::Input) -> bool {
    // SAFETY: reads a field of the live context; `pb` is null for some formats
    unsafe {
        let pb = (*ictx.as_ptr()).pb;
        !pb.is_null() && (*pb).error < 0 && (*pb).error != ffmpeg::sys::AVERROR_EOF
    }
}

unsafe extern "C" fn interrupted(opaque: *mut c_void) -> c_int {
    (*(opaque as *const Shared)).quit.load(Relaxed) as c_int
}

/// Like `ffmpeg::format::input_with_dictionary`, plus an interrupt callback so
/// a stalled network read gives up as soon as the player is dropped.
fn open_input(src: &Source, sh: &Arc<Shared>) -> Result<ffmpeg::format::context::Input> {
    let mut opts = Dictionary::new();
    // Fragmented MP4 (YouTube downloads, say): take the fragments' times from
    // the index at the end of the file. Left on auto, FFmpeg instead hops
    // through every fragment while opening, a request each over the network:
    // a minute before a 20-minute episode starts.
    opts.set("use_mfra_for", "dts");
    let url = match src {
        Source::File(p) => p.to_string_lossy().into_owned(),
        Source::Url { url, auth } => {
            opts.set("reconnect", "1");
            opts.set("reconnect_on_network_error", "1");
            opts.set("reconnect_delay_max", "4");
            opts.set("rw_timeout", "20000000");
            opts.set("user_agent", concat!("Valo/", env!("CARGO_PKG_VERSION")));
            if let Some(a) = auth {
                opts.set("headers", &format!("Authorization: {a}\r\n"));
            }
            url.clone()
        }
    };
    let c_url = CString::new(url)?;
    // SAFETY: mirrors ffmpeg-next's own input_* helpers; `opaque` points into
    // an Arc<Shared> we leak a reference to, so it outlives the context.
    unsafe {
        use ffmpeg::sys;
        let mut ps = sys::avformat_alloc_context();
        if ps.is_null() {
            bail!("out of memory");
        }
        (*ps).interrupt_callback = sys::AVIOInterruptCB {
            callback: Some(interrupted),
            opaque: Arc::into_raw(sh.clone()) as *mut c_void,
        };
        let mut o = opts.disown();
        let r = sys::avformat_open_input(&mut ps, c_url.as_ptr(), ptr::null(), &mut o);
        drop(Dictionary::own(o));
        if r != 0 {
            return Err(ffmpeg::Error::from(r).into()); // ps is freed on failure
        }
        let r = sys::avformat_find_stream_info(ps, ptr::null_mut());
        if r < 0 {
            sys::avformat_close_input(&mut ps);
            return Err(ffmpeg::Error::from(r).into());
        }
        let mut ictx = ffmpeg::format::context::Input::wrap(ps);
        fragmented_duration(&mut ictx);
        Ok(ictx)
    }
}

/// A fragmented MP4 opened from its index (see `use_mfra_for` above) only
/// knows the length of its first fragment. Jump to the last fragment, find
/// where its packets end, and come back to the start: a couple of requests,
/// where reading every fragment's header took hundreds. Other files, whose
/// streams know their frame count, are left alone.
fn fragmented_duration(ictx: &mut ffmpeg::format::context::Input) {
    const FAR: i64 = 100 * 24 * 3600 * 1_000_000; // 100 days, in AV_TIME_BASE
    let fragmented = ictx.format().name().contains("mp4")
        && ictx.streams().count() > 0
        && ictx.streams().all(|s| s.frames() == 0);
    if !fragmented || ictx.seek(FAR, ..FAR).is_err() {
        return;
    }
    let tb: Vec<Rational> = ictx.streams().map(|s| s.time_base()).collect();
    // SAFETY: reads a field of the live context (AV_NOPTS_VALUE when unknown)
    let start = unsafe { (*ictx.as_ptr()).start_time }.max(0);
    let mut end = 0i64;
    for (s, pkt) in ictx.packets().take(20_000) {
        if let Some(pts) = pkt.pts() {
            use ffmpeg::Rescale;
            let t = (pts + pkt.duration()).rescale(tb[s.index()], ffmpeg::rescale::TIME_BASE);
            end = end.max(t - start);
        }
    }
    let _ = ictx.seek(0, ..0);
    if end > ictx.duration() {
        // SAFETY: the context is live and owned by `ictx`
        unsafe { (*ictx.as_mut_ptr()).duration = end };
    }
}

/// "1080p" for a frame size; wide films (1920x800) count by width.
fn quality(w: i32, h: i32) -> String {
    match (w, h) {
        (w, h) if w >= 3800 || h >= 2100 => "2160p".into(),
        (w, h) if w >= 2500 || h >= 1400 => "1440p".into(),
        (w, h) if w >= 1900 || h >= 1060 => "1080p".into(),
        (w, h) if w >= 1260 || h >= 700 => "720p".into(),
        (_, h) => format!("{h}p"),
    }
}

/// Read what's in a video from its headers, without decoding: container,
/// codecs, resolution, audio channels, bitrate, size and duration.
/// Fills in the details page when the server doesn't send `file`.
pub fn probe(src: &Source) -> Result<(crate::api::FileInfo, Option<f64>)> {
    ffmpeg::init()?;
    let sh = Arc::new(Shared::new());
    let ictx = open_input(src, &sh)?;
    let mut info = crate::api::FileInfo {
        container: Some(crate::specs::container(&ictx, &src.name())),
        ..Default::default()
    };
    if let Some(v) = ictx.streams().best(Type::Video) {
        let par = v.parameters();
        info.video_codec = Some(par.id().name().to_owned());
        // SAFETY: par wraps the stream's live AVCodecParameters
        let (w, h) = unsafe { ((*par.as_ptr()).width, (*par.as_ptr()).height) };
        if h > 0 {
            info.quality = Some(quality(w, h));
        }
    }
    if let Some(a) = ictx.streams().best(Type::Audio) {
        let par = a.parameters();
        info.audio_codec = Some(par.id().name().to_owned());
        // SAFETY: as above
        let ch = unsafe { (*par.as_ptr()).ch_layout.nb_channels };
        info.audio_channels = u32::try_from(ch).ok().filter(|c| *c > 0);
    }
    info.bitrate = u64::try_from(ictx.bit_rate()).ok().filter(|b| *b > 0);
    info.size = crate::specs::size(&ictx);
    let d = ictx.duration();
    let duration = (d > 0).then(|| d as f64 / f64::from(ffmpeg::sys::AV_TIME_BASE));
    Ok((info, duration))
}

impl Decoder {
    fn open(src: &Source, audio: &AudioShared, sh: &Arc<Shared>, hw: bool) -> Result<Self> {
        ffmpeg::init()?;
        let ictx = open_input(src, sh)?;
        let (vidx, vtb, vpar) = {
            let s = ictx
                .streams()
                .best(Type::Video)
                .ok_or_else(|| anyhow!("no video stream"))?;
            (s.index(), s.time_base(), s.parameters())
        };
        let mut vctx = codec::context::Context::from_parameters(vpar)?;
        // libavcodec decodes on one thread unless told otherwise: too slow for
        // 4K HEVC, which then falls behind in busy scenes and stutters
        vctx.set_threading(codec::threading::Config {
            kind: codec::threading::Type::Frame,
            count: thread::available_parallelism().map_or(4, |n| n.get().min(MAX_THREADS)),
        });
        if hw {
            *sh.device.lock().unwrap() = crate::hwdec::attach(&mut vctx);
        }
        let vdec = vctx.decoder().video()?;
        let adec = if audio.available {
            open_audio(&ictx).ok().flatten()
        } else {
            None
        };
        let d = ictx.duration();
        let specs = crate::specs::read(&ictx, &src.name());
        Ok(Self {
            specs: Some(specs),
            duration: if d > 0 { d as f64 / 1e6 } else { 0.0 },
            ictx,
            vidx,
            vtb,
            vdec,
            scaler: None,
            audio: adec,
            held: VecDeque::new(),
            need_base: true,
        })
    }

    fn run(&mut self, sh: &Shared, audio: &AudioShared, rx: &Receiver<Cmd>) -> Result<()> {
        let mut skip_until = 0.0;
        let mut drained = false;
        let mut ended = false; // everything is read, not all of it decoded
        let mut failed = false; // … because reading broke off
        let mut errors = 0;
        while !sh.quit.load(Relaxed) {
            // only the newest of several quick skips
            let mut next = rx.try_iter().last();
            while let Some(Cmd::Seek(t)) = next {
                let ts = (t * 1e6) as i64;
                let sought = self.ictx.seek(ts, i64::MIN..ts).is_ok();
                if sought {
                    self.vdec.flush();
                    if let Some(a) = self.audio.as_mut() {
                        a.dec.flush();
                    }
                    self.held.clear();
                }
                // another came during this one: its time is on the clock already
                next = rx.try_iter().last();
                if sought && next.is_none() {
                    sh.vq.lock().unwrap().clear();
                    audio.reset();
                    sh.set_base(t);
                    skip_until = t;
                    self.need_base = false;
                    drained = false;
                    ended = false;
                    errors = 0;
                    failed = false;
                    sh.eof.store(false, Relaxed);
                    sh.failed.store(false, Relaxed);
                }
            }
            if drained {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            let room = sh.vq.lock().unwrap().len() < MAX_QUEUED_FRAMES;
            if room {
                if let Some(pkt) = self.held.pop_front() {
                    self.decode_video(&pkt, sh, skip_until)?;
                    continue;
                }
                if ended {
                    let _ = self.vdec.send_eof();
                    self.drain_video(sh, skip_until)?;
                    drained = true;
                    if failed { &sh.failed } else { &sh.eof }.store(true, Relaxed);
                    continue;
                }
            }
            let starved = self.audio.is_some() && audio.buffered_secs() < 0.3;
            let read_on = room || (starved && self.held.len() < MAX_HELD_PACKETS);
            if ended || !read_on || audio.buffered_secs() > 1.0 {
                thread::sleep(Duration::from_millis(4));
                continue;
            }
            // a new one each time: reading into a used packet doesn't free what
            // it held, and the whole film piled up in memory as it played
            let mut pkt = Packet::empty();
            match pkt.read(&mut self.ictx) {
                Ok(()) => {
                    errors = 0;
                    let i = pkt.stream();
                    if i == self.vidx {
                        if room {
                            self.decode_video(&pkt, sh, skip_until)?;
                        } else {
                            self.held.push_back(pkt);
                        }
                    } else if self.audio.as_ref().is_some_and(|a| a.idx == i)
                        && self.audio.as_mut().unwrap().dec.send_packet(&pkt).is_ok()
                    {
                        self.drain_audio(audio, skip_until)?;
                    }
                }
                Err(ffmpeg::Error::Eof) => {
                    if let Some(a) = self.audio.as_mut() {
                        let _ = a.dec.send_eof();
                    }
                    self.drain_audio(audio, skip_until)?;
                    ended = true;
                    failed = read_failed(&self.ictx);
                }
                Err(e) => {
                    errors += 1;
                    if errors > 400 {
                        // ~2s of nothing but errors: the stream is gone
                        eprintln!("giving up on stream: {e}");
                        drained = true;
                        sh.failed.store(true, Relaxed);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        Ok(())
    }

    fn decode_video(&mut self, pkt: &Packet, sh: &Shared, skip_until: f64) -> Result<()> {
        if self.vdec.send_packet(pkt).is_ok() {
            self.drain_video(sh, skip_until)?;
        }
        Ok(())
    }

    fn drain_video(&mut self, sh: &Shared, skip_until: f64) -> Result<()> {
        let mut f = frame::Video::empty();
        while self.vdec.receive_frame(&mut f).is_ok() {
            let t = secs(f.timestamp().unwrap_or(0), self.vtb);
            if t < skip_until - 0.001 {
                continue; // landed on a keyframe before the seek target
            }
            let gpu = crate::hwdec::on_gpu(&f);
            sh.decoded_on.store(if gpu { 2 } else { 1 }, Relaxed);
            let downloaded;
            let src = if gpu {
                match crate::hwdec::download(&f) {
                    Ok(d) => {
                        downloaded = d;
                        &downloaded
                    }
                    Err(e) => {
                        eprintln!("couldn't copy a frame from the GPU: {e}");
                        continue;
                    }
                }
            } else {
                &f
            };
            // made again when the source changes, as when the decoder falls
            // back from the GPU to software
            let key = ScaleKey::of(src, sh.max_w.load(Relaxed));
            if self.scaler.as_ref().is_none_or(|s| s.key != key) {
                self.scaler = Some(Scaler::new(key)?);
            }
            let rgb = self.scaler.as_ref().unwrap().run(src)?;
            let (w, h) = (rgb.width() as usize, rgb.height() as usize);
            let stride = rgb.stride(0);
            let data = rgb.data(0);
            let mut px = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                px.extend_from_slice(&data[y * stride..y * stride + w * 4]);
            }
            if self.need_base {
                sh.set_base(t);
                self.need_base = false;
            }
            sh.vq
                .lock()
                .unwrap()
                .push_back(VFrame { t, w, h, rgba: px });
        }
        Ok(())
    }

    fn drain_audio(&mut self, audio: &AudioShared, skip_until: f64) -> Result<()> {
        let Some(a) = self.audio.as_mut() else {
            return Ok(());
        };
        let mut f = frame::Audio::empty();
        while a.dec.receive_frame(&mut f).is_ok() {
            if secs(f.timestamp().unwrap_or(0), a.tb) < skip_until - 0.02 {
                continue;
            }
            if f.channel_layout().is_empty() {
                f.set_channel_layout(ChannelLayout::default(f.channels() as i32));
            }
            if a.rs.is_none() {
                a.rs = Some(resampling::Context::get(
                    f.format(),
                    f.channel_layout(),
                    f.rate(),
                    Sample::F32(SampleType::Packed),
                    ChannelLayout::STEREO,
                    audio.rate,
                )?);
            }
            let rs = a.rs.as_mut().unwrap();
            // Room for every sample this frame turns into. Left empty,
            // ffmpeg-next sizes the output like the input, which drops
            // samples when going up in rate (44.1 kHz to 48 kHz: 8% of the
            // audio), and the audio clock then falls behind the picture
            // until playback stalls.
            // SAFETY: rs wraps a live, initialised SwrContext
            let room =
                unsafe { ffmpeg::sys::swr_get_out_samples(rs.as_mut_ptr(), f.samples() as c_int) };
            let mut out = frame::Audio::new(
                Sample::F32(SampleType::Packed),
                room.max(f.samples() as c_int) as usize,
                ChannelLayout::STEREO,
            );
            out.set_rate(audio.rate);
            rs.run(&f, &mut out)?;
            let bytes = out.data(0);
            let n = (out.samples() * 2 * 4).min(bytes.len());
            let samples: Vec<f32> = bytes[..n]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_ne_bytes(*c))
                .collect();
            audio.push(&samples);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same pure red in an HD file and in an SD one: both come out red.
    #[test]
    fn colours_follow_the_files_standard() {
        for (w, h, yuv) in [(1920, 1080, [63, 102, 240]), (640, 480, [82, 90, 240])] {
            let mut f = frame::Video::new(Pixel::YUV420P, w, h);
            for (i, v) in yuv.into_iter().enumerate() {
                f.data_mut(i).fill(v);
            }
            let s = Scaler::new(ScaleKey::of(&f, 1920)).unwrap();
            let px = s.run(&f).unwrap().data(0)[..3].to_vec();
            assert!(px[0] > 250 && px[1] < 6 && px[2] < 6, "{w}x{h}: {px:?}");
        }
    }

    /// A clip with a second of video before its first audio (a fragmented
    /// MP4), like some downloads: playback must still start.
    #[test]
    fn starts_when_audio_comes_late() {
        let dir = std::env::temp_dir().join(format!("valo-late-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("late.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=24",
            ])
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                "4",
            ])
            .args(["-c:v", "libx264", "-bf", "3", "-c:a", "aac"])
            .args([
                "-movflags",
                "+frag_keyframe+empty_moov",
                "-frag_duration",
                "1000000",
            ])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg with libx264 here; skipping");
            return;
        }
        let audio = Arc::new(AudioShared::new(true, 48000));
        let p = Player::open(&Source::File(clip), audio.clone(), false).unwrap();
        assert!(p.meta.has_audio);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while audio.buffered_secs() < 0.25 && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            audio.buffered_secs() >= 0.25,
            "the decoder stalled before reaching the audio"
        );
        drop(p);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A server that goes away halfway: that's not the end of the film.
    #[test]
    fn a_lost_connection_isnt_the_end() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("valo-lost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mkv");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc=size=640x360:rate=24", "-t", "20"])
            .args(["-c:v", "libx264"])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg with libx264 here; skipping");
            return;
        }
        let bytes = std::fs::read(&clip).unwrap();
        let _ = std::fs::remove_dir_all(dir);
        for whole in [true, false] {
            let bytes = bytes.clone();
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/clip.mkv", server.local_addr().unwrap());
            thread::spawn(move || {
                let half = bytes.len() / 2;
                while let Ok((mut c, _)) = server.accept() {
                    let mut buf = [0; 4096];
                    let n = c.read(&mut buf).unwrap_or(0);
                    let ask = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                    let from: usize = ask
                        .split("range: bytes=")
                        .nth(1)
                        .and_then(|r| r.split('-').next()?.parse().ok())
                        .unwrap_or(0);
                    if !whole && from >= half && from < bytes.len() - 20_000 {
                        continue; // gone; the index at the end still opens
                    }
                    let end = if whole || from >= half {
                        bytes.len()
                    } else {
                        half
                    };
                    let _ = write!(
                        c,
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        bytes.len() - from,
                        bytes.len() - 1,
                        bytes.len()
                    );
                    let _ = c.write_all(&bytes[from..end]);
                }
            });
            let audio = Arc::new(AudioShared::new(false, 48000));
            let mut p = Player::open(&Source::Url { url, auth: None }, audio, false).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            while !p.lost() && !p.finished() && std::time::Instant::now() < deadline {
                p.tick(0.1);
                p.take_frame();
                thread::sleep(Duration::from_millis(5));
            }
            assert_eq!((p.finished(), p.lost()), (whole, !whole));
        }
    }

    /// With hardware decoding asked for, frames still come: from the GPU
    /// when there is one that can decode H.264, else in software. 10-bit
    /// H.264, which GPUs don't decode, falls back to software.
    #[test]
    fn hardware_setting_plays() {
        let dir = std::env::temp_dir().join(format!("valo-hwdec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pix) in [("8bit.mp4", "yuv420p"), ("10bit.mp4", "yuv420p10le")] {
            let clip = dir.join(name);
            let made = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi"])
                .args(["-i", "testsrc=size=320x240:rate=24", "-t", "2"])
                .args(["-c:v", "libx264", "-pix_fmt", pix])
                .arg(&clip)
                .status();
            if !made.is_ok_and(|s| s.success()) {
                eprintln!("no ffmpeg with libx264 here; skipping");
                return;
            }
            let audio = Arc::new(AudioShared::new(false, 48000));
            let p = Player::open(&Source::File(clip), audio, true).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while p.sh.vq.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            let f =
                p.sh.vq
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("no frame decoded");
            assert_eq!((f.w, f.h), (320, 240));
            assert_eq!(f.rgba.len(), 320 * 240 * 4);
            let how = p.decoding();
            eprintln!("{name}: {how}");
            if pix == "yuv420p10le" {
                assert!(how.starts_with("Software"), "{how}");
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fragmented MP4 (as YouTube downloads are) opens from the index at its
    /// end instead of reading every fragment, and still knows its full length
    /// and seeks to the right place.
    #[test]
    fn fragmented_mp4_opens_from_its_index() {
        let dir = std::env::temp_dir().join(format!("valo-frag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("frag.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc=size=320x240:rate=24", "-t", "8"])
            .args(["-c:v", "libx264", "-g", "24"])
            .args(["-movflags", "+frag_keyframe+empty_moov"])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg with libx264 here; skipping");
            return;
        }
        let audio = Arc::new(AudioShared::new(false, 48000));
        let mut p = Player::open(&Source::File(clip), audio, false).unwrap();
        // the first fragment alone is about a second long
        assert!(
            (p.meta.duration - 8.0).abs() < 0.1,
            "duration {}",
            p.meta.duration
        );
        p.seek(5.0);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let f = loop {
            if let Some(f) = p.sh.vq.lock().unwrap().pop_front() {
                break f;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no frame after the seek"
            );
            thread::sleep(Duration::from_millis(5));
        };
        assert!((f.t - 5.0).abs() < 0.1, "landed at {}", f.t);
        drop(p);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 44.1 kHz audio (YouTube downloads) played on a 48 kHz device comes
    /// out whole: the audio clock is made of these samples, and when some
    /// were lost it fell behind the picture until playback stalled.
    #[test]
    fn resampled_audio_keeps_every_sample() {
        let dir = std::env::temp_dir().join(format!("valo-resample-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("44k.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc=size=320x240:rate=24", "-f", "lavfi"])
            .args(["-i", "sine=frequency=440:sample_rate=44100", "-t", "0.8"])
            .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg with libx264 here; skipping");
            return;
        }
        let audio = Arc::new(AudioShared::new(true, 48000));
        let p = Player::open(&Source::File(clip), audio.clone(), false).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !p.sh.eof.load(Relaxed) && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let got = audio.buffered_secs();
        assert!((got - 0.8).abs() < 0.04, "{got:.3} s of audio for 0.8 s");
        drop(p);
        let _ = std::fs::remove_dir_all(dir);
    }
}
