use std::{f32::consts::PI, io::stdout};

use anyhow::Result;
use cpal::{
    Device, FromSample, Host, I24, Sample, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::{
        event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
        execute,
    },
    layout::{Constraint, Layout},
    style::Stylize,
};
use ringbuf::{
    HeapRb,
    traits::{Consumer, Producer, Split},
};

fn main() -> Result<()> {
    let terminal = ratatui::init();
    execute!(stdout(), EnableMouseCapture)?;
    let result = run(terminal);
    execute!(stdout(), DisableMouseCapture)?;
    ratatui::restore();
    result
}

fn run(mut terminal: DefaultTerminal) -> Result<()> {
    let rb = HeapRb::<PlayEvent>::new(4);
    let (mut prod, cons) = rb.split();

    let (_host, _device, stream) = setup_stream(cons);
    stream.play().unwrap();

    loop {
        terminal.draw(render)?;
        let event = event::read()?;
        match event {
            Event::Key(key_event) => match key_event.code {
                KeyCode::Char('q') => break Ok(()),
                KeyCode::Char(' ') => {
                    _ = prod.try_push(PlayEvent::SetPlay(true));
                }
                KeyCode::Char('c') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::C4));
                }
                KeyCode::Char('d') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::D4));
                }
                KeyCode::Char('e') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::E4));
                }
                KeyCode::Char('f') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::F4));
                }
                KeyCode::Char('g') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::G4));
                }
                KeyCode::Char('a') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::A4));
                }
                KeyCode::Char('b') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::B4));
                }
                KeyCode::Char('C') => {
                    _ = prod.try_push(PlayEvent::SetNote(Note::C5));
                }
                KeyCode::Char('1') => {
                    _ = prod.try_push(PlayEvent::SetWaveForm(Waveform::Sine));
                }
                KeyCode::Char('2') => {
                    _ = prod.try_push(PlayEvent::SetWaveForm(Waveform::Square));
                }
                KeyCode::Char('3') => {
                    _ = prod.try_push(PlayEvent::SetWaveForm(Waveform::Sawtooth));
                }
                KeyCode::Char('4') => {
                    _ = prod.try_push(PlayEvent::SetWaveForm(Waveform::Triangle));
                }
                _ => {}
            },
            Event::Mouse(mouse_event) => match mouse_event.kind {
                event::MouseEventKind::Down(event::MouseButton::Left) => {
                    let note = match mouse_event.row {
                        0 => Some(Note::C4),
                        1 => Some(Note::D4),
                        2 => Some(Note::E4),
                        3 => Some(Note::F4),
                        4 => Some(Note::G4),
                        5 => Some(Note::A4),
                        6 => Some(Note::B4),
                        7 => Some(Note::C5),
                        _ => None,
                    };
                    if let Some(note) = note {
                        _ = prod.try_push(PlayEvent::SetNote(note));
                        _ = prod.try_push(PlayEvent::SetPlay(true));
                    }
                }
                event::MouseEventKind::Up(event::MouseButton::Left) => {
                    _ = prod.try_push(PlayEvent::SetPlay(false));
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn render(frame: &mut Frame) {
    let layout = Layout::vertical(Constraint::from_lengths([1; 8]))
        .flex(ratatui::layout::Flex::Start)
        .split(frame.area());

    frame.render_widget("C4".reversed(), layout[0]);
    frame.render_widget("D4".reversed(), layout[1]);
    frame.render_widget("E4".reversed(), layout[2]);
    frame.render_widget("F4".reversed(), layout[3]);
    frame.render_widget("G4".reversed(), layout[4]);
    frame.render_widget("A4".reversed(), layout[5]);
    frame.render_widget("B4".reversed(), layout[6]);
    frame.render_widget("C5".reversed(), layout[7]);
}

fn setup_stream(
    receiver: impl Consumer<Item = PlayEvent> + Send + 'static,
) -> (Host, Device, Stream) {
    let host = Host::default();
    let device = host.default_output_device().expect("no device");
    let config = device.default_output_config().unwrap();

    let stream = match config.sample_format() {
        cpal::SampleFormat::I8 => make_stream::<i8>(&device, &config.into(), receiver),
        cpal::SampleFormat::I16 => make_stream::<i16>(&device, &config.into(), receiver),
        cpal::SampleFormat::I24 => make_stream::<I24>(&device, &config.into(), receiver),
        cpal::SampleFormat::I32 => make_stream::<i32>(&device, &config.into(), receiver),
        cpal::SampleFormat::I64 => make_stream::<i64>(&device, &config.into(), receiver),
        cpal::SampleFormat::U8 => make_stream::<u8>(&device, &config.into(), receiver),
        cpal::SampleFormat::U16 => make_stream::<u16>(&device, &config.into(), receiver),
        cpal::SampleFormat::U32 => make_stream::<u32>(&device, &config.into(), receiver),
        cpal::SampleFormat::U64 => make_stream::<u64>(&device, &config.into(), receiver),
        cpal::SampleFormat::F32 => make_stream::<f32>(&device, &config.into(), receiver),
        cpal::SampleFormat::F64 => make_stream::<f64>(&device, &config.into(), receiver),
        _ => unimplemented!(),
    };

    (host, device, stream)
}

fn make_stream<T>(
    device: &Device,
    config: &StreamConfig,
    mut receiver: impl Consumer<Item = PlayEvent> + Send + 'static,
) -> Stream
where
    T: SizedSample + FromSample<f32>,
{
    let num_channels = config.channels as usize;

    let mut playing = false;

    let mut oscillator = Oscillator {
        sample_rate: config.sample_rate.0 as f32,
        phase: 0.0,
        frequency: Note::C4.frequency(),
        waveform: Waveform::Sine,
    };

    let err_fn = |err| eprintln!("Error building output sound stream: {err}");

    let output_data_fn = move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
        match receiver.try_pop() {
            Some(event) => match event {
                PlayEvent::SetNote(note) => oscillator.frequency = note.frequency(),
                PlayEvent::SetPlay(play) => playing = play,
                PlayEvent::SetWaveForm(wave_form) => oscillator.waveform = wave_form,
            },
            _ => {}
        }

        if playing {
            for frame in output.chunks_mut(num_channels) {
                let value = T::from_sample(oscillator.tick());

                // copy the same value to all channels
                for sample in frame.iter_mut() {
                    *sample = value;
                }
            }
        } else {
            for sample in output.iter_mut() {
                *sample = Sample::EQUILIBRIUM;
            }
        }
    };

    let stream = device
        .build_output_stream(&config, output_data_fn, err_fn, None)
        .unwrap();

    stream
}

pub enum Waveform {
    Sine,
    Square,
    Sawtooth,
    Triangle,
}

pub struct Oscillator {
    pub sample_rate: f32,
    pub phase: f32,
    pub frequency: f32,
    pub waveform: Waveform,
}

impl Oscillator {
    fn tick(&mut self) -> f32 {
        // 计算相位增量
        let phase_increment = 2.0 * PI * self.frequency / self.sample_rate;
        self.phase += phase_increment;

        // 保持相位在0到2π之间
        while self.phase >= 2.0 * PI {
            self.phase -= 2.0 * PI;
        }

        // 根据波形类型生成样本
        match self.waveform {
            Waveform::Sine => self.phase.sin(),
            Waveform::Square => {
                if self.phase < PI {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Sawtooth => 2.0 * (self.phase / (2.0 * PI) - 0.5),
            Waveform::Triangle => {
                let t = self.phase / (2.0 * PI);
                2.0 * (0.5 - (t - t.floor() - 0.5).abs())
            }
        }
    }
}

enum PlayEvent {
    SetNote(Note),
    SetWaveForm(Waveform),
    SetPlay(bool),
}

enum Note {
    C4,
    D4,
    E4,
    F4,
    G4,
    A4,
    B4,
    C5,
}

impl Note {
    fn frequency(&self) -> f32 {
        match self {
            Note::C4 => 261.63, // 中央C
            Note::D4 => 293.66,
            Note::E4 => 329.63,
            Note::F4 => 349.23,
            Note::G4 => 392.00,
            Note::A4 => 440.00, // 标准音高
            Note::B4 => 493.88,
            Note::C5 => 523.25,
        }
    }
}
