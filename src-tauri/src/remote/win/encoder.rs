//! H.264 pelo Media Foundation: primeiro o codificador da placa de vídeo, depois o do Windows.

use std::{
    io,
    mem::ManuallyDrop,
    ptr, slice,
    time::{Duration, Instant},
};

use windows::{
    core::{Interface, GUID},
    Win32::{
        Media::MediaFoundation::*,
        System::{
            Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
            Variant::VARIANT,
        },
    },
};

use super::failed;

/// Uma placa que não responde neste prazo não serve para uma tela ao vivo.
const PATIENCE: Duration = Duration::from_millis(500);

pub(super) struct Encoder {
    transform: IMFTransform,
    settings: ICodecAPI,
    /// Só os codificadores de placa avisam por eventos quando querem ou têm um quadro.
    events: Option<IMFMediaEventGenerator>,
    wanted: u32,
    ready: u32,
    size: (u32, u32),
    fps: u8,
    input: u32,
    output: u32,
}

/// Quadro pronto: se é um quadro-chave, o instante e os dados em Annex B.
pub(super) type Packet = (bool, u64, Vec<u8>);

fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn begins_with_format(data: &[u8]) -> bool {
    data.windows(4)
        .take(256)
        .any(|part| part[..3] == [0, 0, 1] && part[3] & 31 == 7)
}

/// Codificadores de placa, do mais indicado ao menos.
unsafe fn cards() -> Vec<IMFTransform> {
    let from = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let to = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let (mut list, mut count): (*mut Option<IMFActivate>, u32) = (ptr::null_mut(), 0);
    let found = MFTEnumEx(
        MFT_CATEGORY_VIDEO_ENCODER,
        MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
        Some(&from),
        Some(&to),
        &mut list,
        &mut count,
    );
    if found.is_err() || list.is_null() {
        return Vec::new();
    }
    let transforms = slice::from_raw_parts_mut(list, count as usize)
        .iter_mut()
        .filter_map(Option::take)
        .filter_map(|item| item.ActivateObject().ok())
        .collect();
    CoTaskMemFree(Some(list.cast_const().cast()));
    transforms
}

impl Encoder {
    /// O Media Foundation já precisa estar ligado nesta thread.
    pub(super) fn new(size: (u32, u32), fps: u8, kbps: u32) -> io::Result<Self> {
        for card in unsafe { cards() } {
            if let Ok(encoder) = unsafe { Self::prepare(card, size, fps, kbps) } {
                return Ok(encoder);
            }
        }
        Self::software(size, fps, kbps)
    }

    fn software(size: (u32, u32), fps: u8, kbps: u32) -> io::Result<Self> {
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
            Self::prepare(transform, size, fps, kbps).map_err(failed)
        }
    }

    unsafe fn prepare(
        transform: IMFTransform,
        size: (u32, u32),
        fps: u8,
        kbps: u32,
    ) -> windows::core::Result<Self> {
        let asynchronous = transform
            .GetAttributes()
            .and_then(|about| {
                let asynchronous = about.GetUINT32(&MF_TRANSFORM_ASYNC)? != 0;
                if asynchronous {
                    about.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
                }
                Ok(asynchronous)
            })
            .unwrap_or(false);
        let (mut input, mut output) = (0, 0);
        // Sem resposta, os números são os de sempre: zero e zero.
        let _ = transform.GetStreamIDs(slice::from_mut(&mut input), slice::from_mut(&mut output));
        let settings: ICodecAPI = transform.cast()?;
        let set = |key: &GUID, value: VARIANT| settings.SetValue(key, &value);
        // O nome de cada ajuste varia entre fabricantes. A baixa latência é a que não pode faltar.
        set(&CODECAPI_AVLowLatencyMode, true.into())?;
        let _ = set(
            &CODECAPI_AVEncCommonRateControlMode,
            (eAVEncCommonRateControlMode_CBR.0 as u32).into(),
        );
        let _ = set(&CODECAPI_AVEncCommonMeanBitRate, (kbps * 1000).into());
        let _ = set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
        let _ = set(&CODECAPI_AVEncMPVGOPSize, 100_000u32.into());

        let describe = |subtype: &GUID| -> windows::core::Result<IMFMediaType> {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
            kind.SetUINT64(&MF_MT_FRAME_RATE, pair(fps.into(), 1))?;
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            Ok(kind)
        };
        let coded = describe(&MFVideoFormat_H264)?;
        coded.SetUINT32(&MF_MT_AVG_BITRATE, kbps * 1000)?;
        coded.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        transform.SetOutputType(output, &coded, 0)?;
        transform.SetInputType(input, &describe(&MFVideoFormat_NV12)?, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        Ok(Self {
            events: asynchronous.then(|| transform.cast()).transpose()?,
            transform,
            settings,
            wanted: 0,
            ready: 0,
            size,
            fps,
            input,
            output,
        })
    }

    pub(super) fn set_rate(&self, kbps: u32) {
        let rate: VARIANT = (kbps * 1000).into();
        let _ = unsafe {
            self.settings
                .SetValue(&CODECAPI_AVEncCommonMeanBitRate, &rate)
        };
    }

    /// Lê os avisos que já chegaram.
    unsafe fn listen(&mut self) {
        let Some(events) = &self.events else { return };
        while let Ok(event) = events.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
            match event.GetType().map(|kind| MF_EVENT_TYPE(kind as i32)) {
                Ok(kind) if kind == METransformNeedInput => self.wanted += 1,
                Ok(kind) if kind == METransformHaveOutput => self.ready += 1,
                _ => {}
            }
        }
    }

    /// Codifica uma imagem NV12 sem folga entre as linhas e devolve o que ficou pronto.
    pub(super) fn encode(
        &mut self,
        image: &[u8],
        at_us: u64,
        key: bool,
    ) -> io::Result<Vec<Packet>> {
        let expected = self.size.0 as usize * self.size.1 as usize * 3 / 2;
        if image.len() != expected {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let until = Instant::now() + PATIENCE;
        let mut packets = Vec::new();
        unsafe {
            if self.events.is_some() {
                self.listen();
                while self.wanted == 0 {
                    self.collect(&mut packets).map_err(failed)?;
                    if Instant::now() >= until {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                    self.listen();
                }
                self.wanted -= 1;
            }
            if key {
                self.settings
                    .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into())
                    .map_err(failed)?;
            }
            let sample = self.wrap(image, at_us).map_err(failed)?;
            self.transform
                .ProcessInput(self.input, &sample, 0)
                .map_err(failed)?;
            // Na baixa latência, cada quadro que entra sai logo.
            loop {
                self.listen();
                self.collect(&mut packets).map_err(failed)?;
                let done = packets.iter().any(|packet| packet.1 >= at_us);
                if self.events.is_none() || done || Instant::now() >= until {
                    return Ok(packets);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    unsafe fn wrap(&self, image: &[u8], at_us: u64) -> windows::core::Result<IMFSample> {
        let buffer = MFCreateMemoryBuffer(image.len() as u32)?;
        let mut data = ptr::null_mut();
        buffer.Lock(&mut data, None, None)?;
        ptr::copy_nonoverlapping(image.as_ptr(), data, image.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(image.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(at_us as i64 * 10)?;
        sample.SetSampleDuration(10_000_000 / i64::from(self.fps.max(1)))?;
        Ok(sample)
    }

    unsafe fn collect(&mut self, packets: &mut Vec<Packet>) -> windows::core::Result<()> {
        loop {
            if self.events.is_some() {
                if self.ready == 0 {
                    return Ok(());
                }
                self.ready -= 1;
            }
            let about = self.transform.GetOutputStreamInfo(self.output)?;
            let provided = about.dwFlags
                & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                    as u32
                != 0;
            let sample = if provided {
                None
            } else {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(about.cbSize.max(1 << 20))?)?;
                Some(sample)
            };
            let mut slot = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: self.output,
                pSample: ManuallyDrop::new(sample),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            }];
            let mut status = 0;
            let result = self.transform.ProcessOutput(0, &mut slot, &mut status);
            let [slot] = slot;
            let sample = ManuallyDrop::into_inner(slot.pSample);
            drop(ManuallyDrop::into_inner(slot.pEvents));
            match result {
                Ok(()) => {}
                Err(problem) if problem.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(problem) if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    let kind = self.transform.GetOutputAvailableType(self.output, 0)?;
                    self.transform.SetOutputType(self.output, &kind, 0)?;
                    continue;
                }
                Err(problem) => return Err(problem),
            }
            if let Some(sample) = sample {
                packets.push(self.unwrap(&sample)?);
            }
        }
    }

    unsafe fn unwrap(&self, sample: &IMFSample) -> windows::core::Result<Packet> {
        let key = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut start, mut length) = (ptr::null_mut(), 0);
        buffer.Lock(&mut start, None, Some(&mut length))?;
        let coded = slice::from_raw_parts(start, length as usize);
        let mut data = Vec::with_capacity(coded.len() + 128);
        if key && !begins_with_format(coded) {
            data.extend(self.format());
        }
        data.extend(coded);
        buffer.Unlock()?;
        Ok((key, (sample.GetSampleTime()? / 10).max(0) as u64, data))
    }

    /// SPS e PPS, quando o codificador não os repete no quadro-chave.
    unsafe fn format(&self) -> Vec<u8> {
        let read = || -> windows::core::Result<Vec<u8>> {
            let kind = self.transform.GetOutputCurrentType(self.output)?;
            let mut data = vec![0; kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)? as usize];
            kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut data, None)?;
            Ok(data)
        };
        read().unwrap_or_default()
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(end) = self.transform.cast::<IMFShutdown>() {
                let _ = end.Shutdown();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// Só quadros sintéticos. Uma edição do Windows sem recursos de mídia não tem codificador.
    #[test]
    fn synthetic_frames_become_playable_h264_with_keys_on_request() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Err(problem) = MFStartup(MF_VERSION, MFSTARTUP_LITE) {
                eprintln!("Media Foundation indisponível: {problem}");
                return;
            }
        }
        let mut encoder = match Encoder::software((1280, 720), 30, 4_000) {
            Ok(encoder) => encoder,
            Err(problem) => {
                eprintln!("codificador indisponível: {problem}");
                return;
            }
        };
        let mut packets = Vec::new();
        for frame in 0..12u64 {
            let mut image = vec![(frame * 9) as u8; 1280 * 720];
            image.resize(1280 * 720 * 3 / 2, 128);
            let key = matches!(frame, 0 | 8);
            packets.extend(
                encoder
                    .encode(&image, 1_000_000 + frame * 33_333, key)
                    .unwrap(),
            );
        }
        assert_eq!(packets.len(), 12);
        for (index, (key, _, data)) in packets.iter().enumerate() {
            assert_eq!(*key, matches!(index, 0 | 8), "{index}");
            assert!(data.starts_with(&[0, 0, 0, 1]) || data.starts_with(&[0, 0, 1]));
            assert_eq!(begins_with_format(data), *key);
        }
    }
}
