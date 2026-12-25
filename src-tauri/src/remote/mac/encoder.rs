//! H.264 pelo codificador do sistema, no modo de baixa latência.

use std::{
    io,
    ptr::{self, NonNull},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        Arc,
    },
};

use block2::RcBlock;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    kCMTimeInvalid, kCMVideoCodecType_H264, CMSampleBuffer, CMTime,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
};
use objc2_core_video::CVImageBuffer;
use objc2_video_toolbox::{
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_AverageBitRate,
    kVTCompressionPropertyKey_ExpectedFrameRate, kVTCompressionPropertyKey_MaxKeyFrameInterval,
    kVTCompressionPropertyKey_ProfileLevel, kVTCompressionPropertyKey_RealTime,
    kVTEncodeFrameOptionKey_ForceKeyFrame, kVTProfileLevel_H264_ConstrainedHigh_AutoLevel,
    kVTVideoEncoderSpecification_EnableLowLatencyRateControl, VTCompressionSession,
    VTEncodeInfoFlags, VTSessionSetProperty,
};

use crate::remote::desk::Sink;

/// O que o codificador deixou de entregar. Com o computador ocupado, ele descarta um quadro ou outro,
/// e isso não é o fim da captura.
#[derive(Default)]
struct Gaps {
    /// A imagem de quem vê ficou para trás.
    behind: AtomicBool,
    /// O próximo quadro precisa ser completo.
    key: AtomicBool,
    score: AtomicU32,
}
impl Gaps {
    /// Cerca de cinco segundos só de descartes, ou dez erros seguidos.
    const LIMIT: u32 = 300;

    fn delivered(&self) {
        self.score.store(0, Ordering::Release);
    }

    /// Falso quando não adianta continuar.
    fn missed(&self, wanted_key: bool, error: bool) -> bool {
        // Um descarte fica fora da sequência. Depois de um erro, ela não é confiável.
        if wanted_key || error {
            self.key.store(true, Ordering::Release);
        }
        self.behind.store(true, Ordering::Release);
        let weight = if error { Self::LIMIT / 10 } else { 1 };
        self.score.fetch_add(weight, Ordering::AcqRel) + weight < Self::LIMIT
    }
}

pub(super) struct Encoder {
    session: CFRetained<VTCompressionSession>,
    sink: Arc<dyn Sink>,
    /// Quadros que entraram e ainda não saíram.
    inside: Arc<AtomicUsize>,
    gaps: Arc<Gaps>,
}

// O VideoToolbox aceita chamadas de várias threads para a mesma sessão.
unsafe impl Send for Encoder {}
unsafe impl Sync for Encoder {}

fn failed(what: &str, code: i32) -> io::Error {
    io::Error::other(format!("{what} ({code})"))
}

/// Relógio dos quadros do sistema, em microssegundos.
pub(super) fn clock() -> i64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut time) };
    time.tv_sec * 1_000_000 + time.tv_nsec / 1000
}

impl Encoder {
    pub(super) fn new(
        (width, height): (u32, u32),
        fps: u8,
        kbps: u32,
        sink: Arc<dyn Sink>,
    ) -> io::Result<Self> {
        let low = CFDictionary::<CFString, CFType>::from_slices(
            &[unsafe { kVTVideoEncoderSpecification_EnableLowLatencyRateControl }],
            &[CFBoolean::new(true).as_ref()],
        );
        let mut session = ptr::null_mut();
        let code = unsafe {
            VTCompressionSession::create(
                None,
                width as i32,
                height as i32,
                kCMVideoCodecType_H264,
                Some(low.as_opaque()),
                None,
                None,
                None,
                ptr::null_mut(),
                NonNull::from(&mut session),
            )
        };
        let session = NonNull::new(session)
            .filter(|_| code == 0)
            .ok_or_else(|| failed("encoder unavailable", code))?;
        let encoder = Self {
            session: unsafe { CFRetained::from_raw(session) },
            sink,
            inside: Arc::default(),
            gaps: Arc::default(),
        };
        let number = CFNumber::new_i32;
        unsafe {
            encoder.set(
                kVTCompressionPropertyKey_RealTime,
                CFBoolean::new(true).as_ref(),
            )?;
            encoder.set(
                kVTCompressionPropertyKey_AllowFrameReordering,
                CFBoolean::new(false).as_ref(),
            )?;
            encoder.set(
                kVTCompressionPropertyKey_ProfileLevel,
                kVTProfileLevel_H264_ConstrainedHigh_AutoLevel.as_ref(),
            )?;
            encoder.set(
                kVTCompressionPropertyKey_ExpectedFrameRate,
                number(fps.into()).as_ref(),
            )?;
            // A rede não perde quadros, então um quadro-chave só vem quando é pedido.
            encoder.set(
                kVTCompressionPropertyKey_MaxKeyFrameInterval,
                number(1_000_000).as_ref(),
            )?;
        }
        encoder.set_rate(kbps)?;
        unsafe { encoder.session.prepare_to_encode_frames() };
        Ok(encoder)
    }

    fn set(&self, key: &CFString, value: &CFType) -> io::Result<()> {
        let session: &CFType = self.session.as_ref();
        match unsafe { VTSessionSetProperty(session, key, Some(value)) } {
            0 => Ok(()),
            code => Err(failed("encoder refused a setting", code)),
        }
    }

    pub(super) fn set_rate(&self, kbps: u32) -> io::Result<()> {
        let rate = CFNumber::new_i32(kbps.saturating_mul(1000).min(i32::MAX as u32) as i32);
        self.set(
            unsafe { kVTCompressionPropertyKey_AverageBitRate },
            rate.as_ref(),
        )
    }

    pub(super) fn full(&self) -> bool {
        self.inside.load(Ordering::Acquire) >= 2
    }

    /// O último quadro não chegou a sair. Uma tela parada não mandaria outro.
    pub(super) fn behind(&self) -> bool {
        self.gaps.behind.load(Ordering::Acquire)
    }

    /// Entrega um quadro. O resultado sai pelo `Sink`, em outra thread.
    pub(super) fn encode(&self, image: &CVImageBuffer, at_us: i64, key: bool) -> io::Result<()> {
        let key = self.gaps.key.swap(false, Ordering::AcqRel) || key;
        self.gaps.behind.store(false, Ordering::Release);
        let (sink, inside) = (self.sink.clone(), self.inside.clone());
        let gaps = self.gaps.clone();
        let done = RcBlock::new(
            move |code: i32, _: VTEncodeInfoFlags, sample: *mut CMSampleBuffer| {
                inside.fetch_sub(1, Ordering::AcqRel);
                let sample = unsafe { sample.as_ref() };
                let dropped = code == 0 && sample.is_none();
                let data = sample
                    .filter(|_| code == 0)
                    .and_then(|sample| unsafe { annex_b(sample) });
                match data {
                    Some((data, key)) => {
                        gaps.delivered();
                        sink.video(key, at_us.max(0) as u64, &data);
                    }
                    None if gaps.missed(key, !dropped) => {}
                    None => sink.lost(),
                }
            },
        );
        let force = CFDictionary::<CFString, CFType>::from_slices(
            &[unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame }],
            &[CFBoolean::new(true).as_ref()],
        );
        self.inside.fetch_add(1, Ordering::AcqRel);
        let code = unsafe {
            self.session.encode_frame_with_output_handler(
                image,
                CMTime::new(at_us, 1_000_000),
                kCMTimeInvalid,
                key.then(|| force.as_opaque()),
                ptr::null_mut(),
                RcBlock::as_ptr(&done),
            )
        };
        if code == 0 {
            return Ok(());
        }
        self.inside.fetch_sub(1, Ordering::AcqRel);
        Err(failed("frame refused", code))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            self.session.complete_frames(kCMTimeInvalid);
            self.session.invalidate();
        }
    }
}

/// Troca os tamanhos do formato da Apple por marcas de início, com SPS e PPS no quadro-chave.
unsafe fn annex_b(sample: &CMSampleBuffer) -> Option<(Vec<u8>, bool)> {
    const START: [u8; 4] = [0, 0, 0, 1];
    let block = sample.data_buffer()?;
    let size = block.data_length();
    let mut raw = vec![0u8; size];
    if block.copy_data_bytes(0, size, NonNull::new(raw.as_mut_ptr().cast())?) != 0 {
        return None;
    }
    let (mut out, mut key, mut at) = (Vec::with_capacity(size + 128), false, 0);
    while at < size {
        let length = u32::from_be_bytes(raw.get(at..at + 4)?.try_into().ok()?) as usize;
        let unit = raw.get(at + 4..at + 4 + length)?;
        if unit.first()? & 31 == 5 && !key {
            key = true;
            let format = sample.format_description()?;
            for index in 0..2 {
                let (mut set, mut length) = (ptr::null(), 0);
                let code = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    &format,
                    index,
                    &mut set,
                    &mut length,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                if code != 0 || set.is_null() {
                    return None;
                }
                out.extend(START);
                out.extend(std::slice::from_raw_parts(set, length));
            }
        }
        out.extend(START);
        out.extend(unit);
        at += 4 + length;
    }
    Some((out, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_video::{CVPixelBuffer, CVPixelBufferCreate};
    use std::{
        sync::Mutex,
        thread,
        time::{Duration, Instant},
    };

    #[derive(Default)]
    struct Kept(Mutex<Vec<(bool, u64, Vec<u8>)>>, AtomicBool);
    impl Sink for Kept {
        fn room(&self) -> bool {
            true
        }
        fn video(&self, key: bool, at_us: u64, data: &[u8]) {
            self.0.lock().unwrap().push((key, at_us, data.to_vec()));
        }
        fn audio(&self, _: u64, _: &[u8]) {}
        fn lost(&self) {
            self.1.store(true, Ordering::Release);
        }
    }

    /// Só quadros sintéticos: nenhuma tela é capturada aqui.
    #[test]
    fn synthetic_frames_become_playable_h264_with_keys_on_request() {
        let kept = Arc::new(Kept::default());
        let encoder = match Encoder::new((1280, 720), 60, 6_000, kept.clone()) {
            Ok(encoder) => encoder,
            // Máquinas virtuais do CI podem não ter o codificador de baixa latência.
            Err(problem) if std::env::var_os("CI").is_some() => {
                eprintln!("codificador indisponível no CI: {problem}");
                return;
            }
            Err(problem) => panic!("{problem}"),
        };
        let mut image: *mut CVPixelBuffer = ptr::null_mut();
        let code = unsafe {
            CVPixelBufferCreate(None, 1280, 720, 0x34323076, None, NonNull::from(&mut image))
        };
        assert_eq!(code, 0);
        let image = unsafe { CFRetained::from_raw(NonNull::new(image).unwrap()) };
        // Como na captura: espera quando o codificador está cheio e repete o que ele descartou.
        let end = Instant::now() + Duration::from_secs(20);
        let mut sent = 0;
        while kept.0.lock().unwrap().len() < 12 {
            assert!(Instant::now() < end, "o codificador parou de entregar");
            if encoder.full() || sent >= 12 && !encoder.behind() {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            encoder
                .encode(&image, 1_000_000 + sent * 16_667, matches!(sent, 0 | 8))
                .unwrap();
            sent += 1;
        }
        encoder.set_rate(1_000).unwrap();
        drop(encoder);
        assert!(!kept.1.load(Ordering::Acquire));
        let kept = kept.0.lock().unwrap();
        assert!(kept.windows(2).all(|pair| pair[0].1 < pair[1].1));
        for (key, _, data) in kept.iter() {
            assert!(data.starts_with(&[0, 0, 0, 1]));
            // Um quadro-chave começa pelo SPS, de onde quem vê tira o formato.
            assert_eq!(data[4] & 31 == 7, *key);
        }
        // Sem descarte, exatamente o primeiro e o nono. Com descarte, o seguinte assume.
        let keys: Vec<_> = kept.iter().filter(|frame| frame.0).map(|f| f.1).collect();
        assert_eq!(keys.len(), 2);
        assert!(kept[0].0 && keys[1] >= 1_000_000 + 8 * 16_667);
        if sent == 12 {
            assert_eq!(keys[1], 1_000_000 + 8 * 16_667);
        }
    }

    #[test]
    fn a_dropped_frame_is_not_the_end_of_the_session() {
        let gaps = Gaps::default();
        assert!(gaps.missed(false, false));
        assert!(gaps.behind.load(Ordering::Acquire) && !gaps.key.load(Ordering::Acquire));
        assert!(gaps.missed(true, false) && gaps.key.load(Ordering::Acquire));
        gaps.delivered();
        assert!((1..Gaps::LIMIT).all(|_| gaps.missed(false, false)));
        assert!(!gaps.missed(false, false));
        gaps.delivered();
        assert!((1..10).all(|_| gaps.missed(false, true)));
        assert!(!gaps.missed(false, true));
    }
}
