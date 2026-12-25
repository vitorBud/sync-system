//! A captura de uma tela, com o som do sistema quando ele foi permitido.

use std::{
    io, mem, ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
    AnyThread, DefinedClass,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMBlockBuffer, CMSampleBuffer, CMTime};
use objc2_core_video::CVImageBuffer;
use objc2_foundation::{NSArray, NSError, NSObject};
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamOutput, SCStreamOutputType,
};

use super::encoder::{clock, Encoder};
use crate::remote::desk::{Capture, Shot, Sink};

const WAIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(50);
/// Depois da última mudança, alguns quadros a mais deixam a imagem parada nítida.
const SETTLE: u8 = 4;
const STILL: Duration = Duration::from_millis(120);
/// Limite do codificador em todos os Macs aceitos.
const LARGEST: (u32, u32) = (3840, 2160);

struct Last {
    image: Option<CFRetained<CVImageBuffer>>,
    changed: Instant,
    at_us: i64,
    key: bool,
    skipped: bool,
    settle: u8,
}

struct Shared {
    encoder: Encoder,
    sink: Arc<dyn Sink>,
    last: Mutex<Last>,
    over: AtomicBool,
}

// As imagens do CoreVideo podem ser usadas de qualquer thread. O acesso passa pelo `Mutex`.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    fn frame(&self, image: Option<CFRetained<CVImageBuffer>>, at_us: i64) {
        let Ok(mut last) = self.last.lock() else {
            return;
        };
        if self.over.load(Ordering::Acquire) {
            return;
        }
        if image.is_some() {
            last.image = image;
            last.changed = Instant::now();
            last.settle = SETTLE;
        }
        if self.encoder.full() || !self.sink.room() {
            last.skipped = true;
            return;
        }
        let at_us = at_us.max(last.at_us + 1);
        let Some(image) = &last.image else { return };
        if self.encoder.encode(image, at_us, last.key).is_err() {
            self.sink.lost();
            return;
        }
        last.at_us = at_us;
        last.key = false;
        last.skipped = false;
    }

    /// A tela parada não gera quadros. Aqui saem o que ficou para trás e o que foi pedido.
    fn tick(&self) {
        let due = self.last.lock().is_ok_and(|mut last| {
            let settling = last.settle > 0 && last.changed.elapsed() > STILL;
            last.settle -= settling as u8;
            last.key || last.skipped || settling
        });
        if due {
            self.frame(None, clock());
        }
    }

    fn sound(&self, sample: &CMSampleBuffer) {
        if let Some(data) = unsafe { pcm(sample) } {
            let at = unsafe { sample.presentation_time_stamp().seconds() } * 1e6;
            self.sink.audio(at.max(0.0) as u64, &data);
        }
    }
}

/// De dois canais separados em ponto flutuante para um par de 16 bits por amostra.
unsafe fn pcm(sample: &CMSampleBuffer) -> Option<Vec<u8>> {
    #[repr(C)]
    struct Two(AudioBufferList, AudioBuffer);
    let mut list: Two = mem::zeroed();
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    let code = sample.audio_buffer_list_with_retained_block_buffer(
        ptr::null_mut(),
        (&raw mut list).cast(),
        mem::size_of::<Two>(),
        None,
        None,
        0,
        &mut block,
    );
    let _block = CFRetained::from_raw(ptr::NonNull::new(block)?);
    if code != 0 || list.0.mNumberBuffers != 2 {
        return None;
    }
    let read = |buffer: &AudioBuffer| {
        let data = buffer.mData.cast::<f32>().cast_const();
        (!data.is_null() && data.is_aligned())
            .then(|| std::slice::from_raw_parts(data, buffer.mDataByteSize as usize / 4))
    };
    let (left, right) = (read(&list.0.mBuffers[0])?, read(&list.1)?);
    let level = |value: f32| ((value.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes();
    Some(
        left.iter()
            .zip(right)
            .flat_map(|(left, right)| [level(*left), level(*right)])
            .flatten()
            .collect(),
    )
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Arc<Shared>]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn sample(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            let shared = self.ivars();
            if kind == SCStreamOutputType::Audio {
                shared.sound(sample);
            } else if let Some(image) = unsafe { sample.image_buffer() } {
                let at = unsafe { sample.presentation_time_stamp().seconds() } * 1e6;
                shared.frame(Some(image), at as i64);
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stopped(&self, _: &SCStream, _: &NSError) {
            let shared = self.ivars();
            if !shared.over.load(Ordering::Acquire) {
                shared.sink.lost();
            }
        }
    }
);

impl Output {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(shared);
        unsafe { msg_send![super(this), init] }
    }
}

/// A tela inteira. O aviso de sessão ativa também aparece para quem vê.
pub(super) fn display(id: u32) -> io::Result<Retained<SCContentFilter>> {
    struct Found(Retained<SCContentFilter>);
    // O filtro não muda depois de criado.
    unsafe impl Send for Found {}
    let (sender, found) = mpsc::sync_channel(1);
    let block = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
        let filter = unsafe { content.as_ref() }.and_then(|content| unsafe {
            let displays = content.displays();
            let display = displays.iter().find(|display| display.displayID() == id)?;
            Some(Found(SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::new(),
            )))
        });
        let _ = sender.try_send(filter);
    });
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };
    found
        .recv_timeout(WAIT)
        .ok()
        .flatten()
        .map(|found| found.0)
        .ok_or_else(|| io::Error::other("display unavailable"))
}

pub(super) struct Camera {
    stream: Retained<SCStream>,
    output: Retained<Output>,
    shared: Arc<Shared>,
}

// O ScreenCaptureKit não prende o `SCStream` a uma thread.
unsafe impl Send for Camera {}

/// Cabe no limite pedido sem mudar a proporção, com lados pares.
fn fit((width, height): (u32, u32), limit: u16) -> (u32, u32) {
    let tallest = match limit {
        0 => LARGEST.1,
        limit => LARGEST.1.min(limit.into()),
    };
    let scale = (tallest as f64 / height as f64)
        .min(LARGEST.0 as f64 / width as f64)
        .min(1.0);
    let even = |side: u32| ((side as f64 * scale).round() as u32 & !1).max(2);
    (even(width), even(height))
}

impl Camera {
    pub(super) fn start(
        filter: &SCContentFilter,
        source: (u32, u32),
        shot: Shot,
        sink: Arc<dyn Sink>,
    ) -> io::Result<Self> {
        if source.0 == 0 || source.1 == 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let size = fit(source, shot.height);
        let shared = Arc::new(Shared {
            encoder: Encoder::new(size, shot.fps, shot.kbps, sink.clone())?,
            sink,
            last: Mutex::new(Last {
                image: None,
                changed: Instant::now(),
                at_us: 0,
                key: true,
                skipped: false,
                settle: 0,
            }),
            over: AtomicBool::new(false),
        });
        let output = Output::new(shared.clone());
        let queue = DispatchQueue::new("sync.remote.capture", None);
        let failed = |_| io::Error::other("capture refused");
        let stream = unsafe {
            let config = SCStreamConfiguration::new();
            config.setWidth(size.0 as usize);
            config.setHeight(size.1 as usize);
            config.setMinimumFrameInterval(CMTime::new(1, shot.fps.into()));
            // Dois planos de vídeo, o formato que o codificador recebe sem converter.
            config.setPixelFormat(0x3432_3076);
            config.setQueueDepth(4);
            config.setShowsCursor(true);
            if shot.audio {
                config.setCapturesAudio(true);
                config.setExcludesCurrentProcessAudio(true);
                config.setSampleRate(48_000);
                config.setChannelCount(2);
            }
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                filter,
                &config,
                Some(ProtocolObject::from_ref(&*output)),
            );
            let listener = ProtocolObject::from_ref(&*output);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    listener,
                    SCStreamOutputType::Screen,
                    Some(&queue),
                )
                .map_err(failed)?;
            if shot.audio {
                stream
                    .addStreamOutput_type_sampleHandlerQueue_error(
                        listener,
                        SCStreamOutputType::Audio,
                        Some(&queue),
                    )
                    .map_err(failed)?;
            }
            stream
        };
        // A partir daqui, qualquer saída passa pelo `Drop` e para a captura.
        let camera = Self {
            stream,
            output,
            shared,
        };
        let (sender, started) = mpsc::sync_channel(1);
        let block = RcBlock::new(move |problem: *mut NSError| {
            let _ = sender.try_send(problem.is_null());
        });
        unsafe {
            camera
                .stream
                .startCaptureWithCompletionHandler(Some(&block))
        };
        if !matches!(started.recv_timeout(WAIT), Ok(true)) {
            return Err(io::Error::other("capture did not start"));
        }
        let shared = Arc::downgrade(&camera.shared);
        thread::Builder::new()
            .name("sync-remote-frames".into())
            .spawn(move || {
                while let Some(shared) = shared.upgrade() {
                    if shared.over.load(Ordering::Acquire) {
                        break;
                    }
                    shared.tick();
                    drop(shared);
                    thread::sleep(TICK);
                }
            })?;
        Ok(camera)
    }
}

impl Capture for Camera {
    fn set_rate(&self, kbps: u32) {
        let _ = self.shared.encoder.set_rate(kbps);
    }

    fn refresh(&self) {
        if let Ok(mut last) = self.shared.last.lock() {
            last.key = true;
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.shared.over.store(true, Ordering::Release);
        let (sender, stopped) = mpsc::sync_channel(1);
        let block = RcBlock::new(move |_: *mut NSError| {
            let _ = sender.try_send(());
        });
        unsafe { self.stream.stopCaptureWithCompletionHandler(Some(&block)) };
        let _ = stopped.recv_timeout(Duration::from_secs(1));
        let listener = ProtocolObject::from_ref(&*self.output);
        for kind in [SCStreamOutputType::Screen, SCStreamOutputType::Audio] {
            let _ = unsafe { self.stream.removeStreamOutput_type_error(listener, kind) };
        }
        if let Ok(mut last) = self.shared.last.lock() {
            last.image = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_keeps_its_shape_and_never_grows() {
        assert_eq!(fit((2560, 1600), 1080), (1728, 1080));
        assert_eq!(fit((1366, 768), 1080), (1366, 768));
        assert_eq!(fit((5120, 2880), 0), (3840, 2160));
        assert_eq!(fit((5120, 1440), 0), (3840, 1080));
        assert_eq!(fit((1080, 1920), 720), (404, 720));
    }
}
