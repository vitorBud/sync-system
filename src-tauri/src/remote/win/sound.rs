//! O som que sai deste computador, já em 16 bits, dois canais e 48 kHz.

use std::{io, ptr, slice};

use windows::Win32::{
    Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVE_FORMAT_PCM,
    },
    System::{
        Com::{CoCreateInstance, CLSCTX_ALL},
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    },
};

use super::failed;
use crate::remote::desk::Sink;

const FRAME: u16 = 4;

/// Relógio comum da imagem e do som, em microssegundos.
pub(super) fn clock() -> u64 {
    let (mut now, mut rate) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut now);
        let _ = QueryPerformanceFrequency(&mut rate);
    }
    (i128::from(now) * 1_000_000 / i128::from(rate.max(1))) as u64
}

pub(super) struct Sound {
    client: IAudioClient,
    source: IAudioCaptureClient,
}

impl Sound {
    pub(super) fn open() -> io::Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 48_000 * u32::from(FRAME),
            nBlockAlign: FRAME,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(failed)?;
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(failed)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(failed)?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK
                        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(failed)?;
            let source = client.GetService().map_err(failed)?;
            client.Start().map_err(failed)?;
            Ok(Self { client, source })
        }
    }

    pub(super) fn read(&self, sink: &dyn Sink) -> io::Result<()> {
        unsafe {
            while self.source.GetNextPacketSize().map_err(failed)? > 0 {
                let (mut data, mut frames, mut flags) = (ptr::null_mut(), 0, 0);
                self.source
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                    .map_err(failed)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if !silent && !data.is_null() && frames > 0 {
                    let size = frames as usize * usize::from(FRAME);
                    sink.audio(clock(), slice::from_raw_parts(data, size));
                }
                self.source.ReleaseBuffer(frames).map_err(failed)?;
            }
        }
        Ok(())
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
