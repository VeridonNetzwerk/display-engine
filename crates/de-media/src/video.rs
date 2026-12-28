// SPDX-License-Identifier: GPL-3.0-or-later
//! Videos via Windows Media Foundation (built into Windows, no additional software).
//!
//! The source reader decodes and converts to RGB32 (BGRX). At the end of the file the file is
//! reopened, so the video loops. Audio is not read.

#[allow(unused_imports)]
use crate::{Frame, FrameSource, MAX_SIDE, MIN_DELAY, MediaError};
#[allow(unused_imports)]
use image::RgbaImage;
#[allow(unused_imports)]
use std::path::{Path, PathBuf};
#[allow(unused_imports)]
use std::time::Duration;

#[cfg(windows)]
pub use imp::VideoSource;
#[cfg(windows)]
pub(crate) use imp::{ensure_mf as ensure_mf_pub, wide as wide_pub};

static HARDWARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Hardware decoding for videos opened afterwards (setting "Video-Framework").
pub fn set_hardware(on: bool) {
    HARDWARE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn hardware() -> bool {
    HARDWARE.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::Cell;
    use std::sync::OnceLock;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{Interface, PCWSTR};

    thread_local!(static COM_READY: Cell<bool> = const { Cell::new(false) });

    /// Start COM (MTA) for the calling thread and Media Foundation for the process.
    pub(crate) fn ensure_mf() -> Result<(), MediaError> {
        COM_READY.with(|c| {
            if !c.get() {
                // S_FALSE (already initialized) and RPC_E_CHANGED_MODE (STA) are both usable.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                c.set(true);
            }
        });
        static MF: OnceLock<Result<(), String>> = OnceLock::new();
        MF.get_or_init(|| {
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| e.to_string())
        })
        .clone()
        .map_err(|e| MediaError::Unreadable(format!("Media Foundation missing: {e}")))
    }

    pub(crate) fn wide(path: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn err(e: windows::core::Error) -> MediaError {
        MediaError::Unreadable(format!("Video: {} ({:#010x})", e.message(), e.code().0))
    }

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    struct Reader {
        reader: IMFSourceReader,
        width: u32,
        height: u32,
        frame_time: Duration,
    }

    fn open_reader(path: &Path) -> Result<Reader, MediaError> {
        if !path.is_file() {
            return Err(MediaError::Missing(path.to_path_buf()));
        }
        ensure_mf()?;
        let w = wide(path);
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 2).map_err(err)?;
            let attrs = attrs.ok_or(MediaError::Unreadable("Video: no attributes".into()))?;
            attrs
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .map_err(err)?;
            if super::hardware() {
                attrs
                    .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)
                    .map_err(err)?;
            }
            let reader = MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), &attrs).map_err(err)?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(err)?;
            reader
                .SetStreamSelection(VIDEO, true)
                .map_err(|_| MediaError::Empty)?;
            let mt = MFCreateMediaType().map_err(err)?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(err)?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(err)?;
            reader.SetCurrentMediaType(VIDEO, None, &mt).map_err(err)?;
            let mut r = Reader {
                reader,
                width: 0,
                height: 0,
                frame_time: Duration::from_millis(33),
            };
            r.read_format()?;
            Ok(r)
        }
    }

    impl Reader {
        fn read_format(&mut self) -> Result<(), MediaError> {
            unsafe {
                let cur = self.reader.GetCurrentMediaType(VIDEO).map_err(err)?;
                let size = cur.GetUINT64(&MF_MT_FRAME_SIZE).map_err(err)?;
                self.width = (size >> 32) as u32;
                self.height = size as u32;
                if let Ok(rate) = cur.GetUINT64(&MF_MT_FRAME_RATE) {
                    let (num, den) = (rate >> 32, (rate as u32) as u64);
                    if num > 0 && den > 0 {
                        self.frame_time = Duration::from_nanos(den * 1_000_000_000 / num);
                    }
                }
            }
            if self.width == 0 || self.height == 0 {
                return Err(MediaError::Empty);
            }
            if self.width > MAX_SIDE || self.height > MAX_SIDE {
                return Err(MediaError::TooLarge(self.width, self.height));
            }
            Ok(())
        }

        /// Next image or `None` at the end of the file.
        fn read(&mut self) -> Result<Option<Frame>, MediaError> {
            // Gaps in the stream yield calls without an image; this must not happen endlessly.
            for _ in 0..10_000 {
                let mut flags = 0u32;
                let mut sample: Option<IMFSample> = None;
                unsafe {
                    self.reader
                        .ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))
                        .map_err(err)?;
                }
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    self.read_format()?;
                }
                if let Some(s) = sample {
                    return Ok(Some(self.convert(&s)?));
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok(None);
                }
                if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                    return Err(MediaError::Unreadable("Video: read error".into()));
                }
            }
            Err(MediaError::Unreadable("Video: no images".into()))
        }

        fn convert(&self, s: &IMFSample) -> Result<Frame, MediaError> {
            let (w, h) = (self.width as usize, self.height as usize);
            let mut out = vec![0u8; w * h * 4];
            unsafe {
                let dur = s.GetSampleDuration().unwrap_or(0);
                let buf = s.ConvertToContiguousBuffer().map_err(err)?;
                if let Ok(b2) = buf.cast::<IMF2DBuffer>() {
                    let mut p: *mut u8 = std::ptr::null_mut();
                    let mut pitch = 0i32;
                    b2.Lock2D(&mut p, &mut pitch).map_err(err)?;
                    copy_bgrx(p, pitch as isize, w, h, &mut out);
                    let _ = b2.Unlock2D();
                } else {
                    let mut p: *mut u8 = std::ptr::null_mut();
                    let mut len = 0u32;
                    buf.Lock(&mut p, None, Some(&mut len)).map_err(err)?;
                    if (len as usize) < w * h * 4 {
                        let _ = buf.Unlock();
                        return Err(MediaError::Unreadable(
                            "Video: image buffer too small".into(),
                        ));
                    }
                    copy_bgrx(p, (w * 4) as isize, w, h, &mut out);
                    let _ = buf.Unlock();
                }
                let delay = if dur > 0 {
                    Duration::from_nanos(dur as u64 * 100)
                } else {
                    self.frame_time
                };
                let image = RgbaImage::from_raw(self.width, self.height, out)
                    .ok_or(MediaError::Unreadable("Video: image size".into()))?;
                Ok(Frame {
                    image,
                    delay: delay.max(MIN_DELAY),
                })
            }
        }
    }

    /// BGRX rows (spacing `pitch`, may also be negative) to RGBA, alpha = 255.
    ///
    /// # Safety
    /// `p` must point to `h` rows of at least `w * 4` bytes each at spacing `pitch`.
    unsafe fn copy_bgrx(p: *const u8, pitch: isize, w: usize, h: usize, out: &mut [u8]) {
        for y in 0..h {
            let row = unsafe { std::slice::from_raw_parts(p.offset(y as isize * pitch), w * 4) };
            let dst = &mut out[y * w * 4..(y + 1) * w * 4];
            for (d, s) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row.as_chunks::<4>().0)
            {
                *d = [s[2], s[1], s[0], 255];
            }
        }
    }

    pub struct VideoSource {
        path: PathBuf,
        reader: Reader,
        shown_any: bool,
    }

    // The source reader is free-threaded (MTA); every thread using it calls
    // `ensure_mf` beforehand.
    unsafe impl Send for VideoSource {}

    impl VideoSource {
        pub fn open(path: &Path) -> Result<Self, MediaError> {
            Ok(Self {
                path: path.to_path_buf(),
                reader: open_reader(path)?,
                shown_any: false,
            })
        }

        pub fn size(&self) -> (u32, u32) {
            (self.reader.width, self.reader.height)
        }
    }

    impl FrameSource for VideoSource {
        fn next_frame(&mut self) -> Result<Frame, MediaError> {
            ensure_mf()?;
            for _ in 0..2 {
                match self.reader.read()? {
                    Some(f) => {
                        self.shown_any = true;
                        return Ok(f);
                    }
                    None if !self.shown_any => return Err(MediaError::Empty),
                    None => self.reader = open_reader(&self.path)?,
                }
            }
            Err(MediaError::Empty)
        }
    }

    // For tests: write a short video with solid-color images (H.264 in MP4, Windows encoder).
    #[doc(hidden)]
    pub fn write_test_video(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        colors: &[[u8; 3]],
    ) -> Result<(), MediaError> {
        ensure_mf()?;
        let w = wide(path);
        unsafe {
            let writer = MFCreateSinkWriterFromURL(
                PCWSTR(w.as_ptr()),
                None::<&IMFByteStream>,
                None::<&IMFAttributes>,
            )
            .map_err(err)?;
            let size = ((width as u64) << 32) | height as u64;
            let rate = ((fps as u64) << 32) | 1;
            let out = MFCreateMediaType().map_err(err)?;
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(err)?;
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(err)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 2_000_000).map_err(err)?;
            out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(err)?;
            out.SetUINT64(&MF_MT_FRAME_SIZE, size).map_err(err)?;
            out.SetUINT64(&MF_MT_FRAME_RATE, rate).map_err(err)?;
            out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)
                .map_err(err)?;
            let stream = writer.AddStream(&out).map_err(err)?;
            let inp = MFCreateMediaType().map_err(err)?;
            inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(err)?;
            inp.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(err)?;
            inp.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(err)?;
            inp.SetUINT64(&MF_MT_FRAME_SIZE, size).map_err(err)?;
            inp.SetUINT64(&MF_MT_FRAME_RATE, rate).map_err(err)?;
            inp.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)
                .map_err(err)?;
            writer
                .SetInputMediaType(stream, &inp, None::<&IMFAttributes>)
                .map_err(err)?;
            writer.BeginWriting().map_err(err)?;
            let len = width * height * 4;
            let dur = 10_000_000i64 / fps as i64;
            for (i, c) in colors.iter().enumerate() {
                let buf = MFCreateMemoryBuffer(len).map_err(err)?;
                let mut p: *mut u8 = std::ptr::null_mut();
                buf.Lock(&mut p, None, None).map_err(err)?;
                let px = std::slice::from_raw_parts_mut(p, len as usize);
                for d in px.as_chunks_mut::<4>().0 {
                    *d = [c[2], c[1], c[0], 255];
                }
                buf.Unlock().map_err(err)?;
                buf.SetCurrentLength(len).map_err(err)?;
                let s = MFCreateSample().map_err(err)?;
                s.AddBuffer(&buf).map_err(err)?;
                s.SetSampleTime(i as i64 * dur).map_err(err)?;
                s.SetSampleDuration(dur).map_err(err)?;
                writer.WriteSample(stream, &s).map_err(err)?;
            }
            writer.Finalize().map_err(err)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use imp::write_test_video;

#[cfg(not(windows))]
pub struct VideoSource;

#[cfg(not(windows))]
impl VideoSource {
    pub fn open(_path: &Path) -> Result<Self, MediaError> {
        Err(MediaError::Unreadable(
            "Videos currently only work on Windows".into(),
        ))
    }
}

#[cfg(not(windows))]
impl FrameSource for VideoSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        Err(MediaError::Empty)
    }
}
