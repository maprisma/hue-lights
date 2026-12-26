//! Lightweight WASAPI capture binary (`maprisma-lights-capture.exe`) streaming mono 16 kHz s16le
//! PCM to stdout from either default playback (loopback `--source system`) or `--source mic`.

use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, StreamConfig};

struct Resampler {
    in_rate: f64,
    out_rate: f64,
    pos: f64,
    prev: Option<f32>,
}

impl Resampler {
    fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            in_rate: in_rate.max(1) as f64,
            out_rate: out_rate.max(1) as f64,
            pos: 0.0,
            prev: None,
        }
    }

    fn push_mono(&mut self, mono: &[f32], out_pcm: &mut Vec<u8>) {
        if mono.is_empty() {
            return;
        }
        let ratio = self.in_rate / self.out_rate;
        let prev = self.prev.unwrap_or(mono[0]);
        let total = mono.len() as f64;
        while self.pos < total {
            let idx = self.pos.floor() as isize;
            let frac = (self.pos - self.pos.floor()) as f32;
            let s0 = if idx < 0 { prev } else { mono[idx as usize] };
            let s1 = if idx + 1 < mono.len() as isize {
                mono[(idx + 1) as usize]
            } else {
                s0
            };
            let sample = (s0 + (s1 - s0) * frac).clamp(-1.0, 1.0);
            let q = (sample * 32767.0) as i16;
            out_pcm.extend_from_slice(&q.to_le_bytes());
            self.pos += ratio;
        }
        self.pos -= total;
        self.prev = Some(*mono.last().unwrap_or(&0.0));
    }
}

fn push_interleaved_to_mono<T: Sample>(data: &[T], channels: usize, scratch: &mut Vec<f32>)
where
    f32: FromSample<T>,
{
    scratch.clear();
    let ch = channels.max(1);
    let inv = 1.0 / ch as f32;
    for frame in data.chunks(ch) {
        let mut sum = 0.0_f32;
        for &s in frame {
            sum += s.to_sample::<f32>();
        }
        scratch.push(sum * inv);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut source = "system";
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--source" && i + 1 < args.len() {
            source = if args[i + 1] == "mic" { "mic" } else { "system" };
            i += 2;
        } else {
            i += 1;
        }
    }

    let host = cpal::default_host();
    let device = if source == "mic" {
        host.default_input_device()
    } else {
        host.default_output_device()
    };
    let Some(device) = device else {
        std::process::exit(2);
    };

    let supported = if source == "mic" {
        device.default_input_config()
    } else {
        device.default_output_config()
    };
    let Ok(cfg) = supported else {
        std::process::exit(3);
    };

    let sample_format = cfg.sample_format();
    let stream_cfg: StreamConfig = cfg.into();
    let channels = stream_cfg.channels as usize;
    let in_rate = stream_cfg.sample_rate;

    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(32);
    let (err_tx, err_rx) = mpsc::channel::<()>();
    let err_cb = move |_err| {
        let _ = err_tx.send(());
    };

    macro_rules! build_stream {
        ($ty:ty) => {{
            let mut resampler = Resampler::new(in_rate, 16_000);
            let mut mono = Vec::with_capacity(2048);
            let tx_c = tx.clone();
            device.build_input_stream(
                stream_cfg.clone(),
                move |data: &[$ty], _| {
                    push_interleaved_to_mono(data, channels, &mut mono);
                    let mut out = Vec::with_capacity(mono.len() * 2);
                    resampler.push_mono(&mono, &mut out);
                    if !out.is_empty() {
                        let _ = tx_c.try_send(out);
                    }
                },
                err_cb,
                None,
            )
        }};
    }

    let stream = match sample_format {
        SampleFormat::F32 => build_stream!(f32),
        SampleFormat::F64 => build_stream!(f64),
        SampleFormat::I16 => build_stream!(i16),
        SampleFormat::I32 => build_stream!(i32),
        SampleFormat::U16 => build_stream!(u16),
        SampleFormat::U32 => build_stream!(u32),
        SampleFormat::I8 => build_stream!(i8),
        SampleFormat::U8 => build_stream!(u8),
        _ => std::process::exit(4),
    };

    let Ok(stream) = stream else {
        std::process::exit(5);
    };
    if stream.play().is_err() {
        std::process::exit(6);
    }

    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    loop {
        if err_rx.try_recv().is_ok() {
            std::process::exit(7);
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                if handle.write_all(&bytes).is_err() || handle.flush().is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_downsamples_48k_to_16k_mono_pcm() {
        let mut resampler = Resampler::new(48_000, 16_000);
        let input = vec![0.5_f32; 480];
        let mut out = Vec::new();
        resampler.push_mono(&input, &mut out);
        assert_eq!(out.len(), 160 * 2);
        let first = i16::from_le_bytes([out[0], out[1]]);
        assert!((first - 16383).abs() <= 2);
    }
}
