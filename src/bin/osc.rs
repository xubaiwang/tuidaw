use cpal::{
    FromSample, Sample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::f32::consts::PI;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

// 定义波形类型
#[derive(Debug, Clone)]
enum Waveform {
    Sine,
    Square,
    Sawtooth,
    Triangle,
}

struct Oscillator {
    sample_rate: f32,
    frequency: f32,
    phase: f32,
    waveform: Waveform,
}

impl Oscillator {
    fn new(sample_rate: f32, frequency: f32, waveform: Waveform) -> Self {
        Oscillator {
            sample_rate,
            frequency,
            phase: 0.0,
            waveform,
        }
    }

    // 更新频率
    fn set_frequency(&mut self, frequency: f32) {
        self.frequency = frequency;
    }

    // 切换波形
    fn set_waveform(&mut self, waveform: Waveform) {
        self.waveform = waveform;
    }

    // 生成下一个样本
    fn next_sample(&mut self) -> f32 {}
}

fn main() -> Result<(), anyhow::Error> {
    // 获取默认音频主机
    let host = cpal::default_host();

    // 获取默认输出设备
    let device = host.default_output_device().expect("没有找到默认输出设备");
    println!("使用输出设备: {}", device.name()?);

    // 获取支持的配置
    let mut configs = device.supported_output_configs()?;

    // 选择第一个支持的配置
    let config = configs
        .next()
        .expect("没有找到支持的配置")
        .with_max_sample_rate();

    // 准备 oscillator
    let sample_rate = config.sample_rate().0 as f32;
    let mut oscillator = Oscillator::new(sample_rate, 440.0, Waveform::Sine); // 440Hz是A4音

    // 创建通道用于在主线程和音频回调之间通信
    let (tx, rx) = mpsc::channel();

    // 克隆发送器用于控制线程
    let tx_control = tx.clone();

    // 启动控制线程，允许用户更改频率和波形
    thread::spawn(move || {
        println!("\n控制指令:");
        println!("  f<频率> - 设置频率 (例如: f440)");
        println!("  s - 正弦波");
        println!("  q - 方波");
        println!("  a - 锯齿波");
        println!("  t - 三角波");
        println!("  exit - 退出程序");

        let mut input = String::new();
        loop {
            input.clear();
            std::io::stdin().read_line(&mut input).unwrap();
            let input = input.trim();

            if input.starts_with('f') {
                if let Ok(freq) = input[1..].parse() {
                    let _ = tx_control.send(ControlMessage::SetFrequency(freq));
                }
            } else {
                match input {
                    "s" => {
                        let _ = tx_control.send(ControlMessage::SetWaveform(Waveform::Sine));
                    }
                    "q" => {
                        let _ = tx_control.send(ControlMessage::SetWaveform(Waveform::Square));
                    }
                    "a" => {
                        let _ = tx_control.send(ControlMessage::SetWaveform(Waveform::Sawtooth));
                    }
                    "t" => {
                        let _ = tx_control.send(ControlMessage::SetWaveform(Waveform::Triangle));
                    }
                    "exit" => {
                        let _ = tx_control.send(ControlMessage::Exit);
                        break;
                    }
                    _ => println!("未知指令"),
                }
            }
        }
    });

    // 定义控制消息类型
    enum ControlMessage {
        SetFrequency(f32),
        SetWaveform(Waveform),
        Exit,
    }

    // 根据样本格式处理音频输出
    match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let stream = device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    // 检查是否有控制消息
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            ControlMessage::SetFrequency(freq) => {
                                oscillator.set_frequency(freq);
                                println!("设置频率为: {}Hz", freq);
                            }
                            ControlMessage::SetWaveform(waveform) => {
                                oscillator.set_waveform(waveform.clone());
                                println!("切换波形: {:?}", waveform);
                            }
                            ControlMessage::Exit => {
                                // 这里无法直接退出，需要在主线程处理
                            }
                        }
                    }

                    // 填充音频数据
                    for sample in data {
                        *sample = oscillator.next_sample() * 0.3; // 降低振幅避免削波
                    }
                },
                move |err| {
                    eprintln!("音频错误: {}", err);
                },
                None,
            )?;

            // 开始播放音频
            stream.play()?;

            // 保持主线程运行
            loop {
                thread::sleep(Duration::from_secs(1000));
                // 检查是否需要退出
                // if let Ok(ControlMessage::Exit) = rx.try_recv() {
                //     break;
                // }
            }

            // 停止播放
            stream.pause()?;
        }
        cpal::SampleFormat::I16 => {
            let stream = device.build_output_stream(
                &config.into(),
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    // 检查控制消息
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            ControlMessage::SetFrequency(freq) => {
                                oscillator.set_frequency(freq);
                                println!("设置频率为: {}Hz", freq);
                            }
                            ControlMessage::SetWaveform(waveform) => {
                                oscillator.set_waveform(waveform.clone());
                                println!("切换波形: {:?}", waveform);
                            }
                            ControlMessage::Exit => {}
                        }
                    }

                    // 填充音频数据
                    for sample in data {
                        let f32_sample = oscillator.next_sample() * 0.3;
                        *sample = i16::from_sample(f32_sample);
                    }
                },
                move |err| {
                    eprintln!("音频错误: {}", err);
                },
                None,
            )?;

            stream.play()?;

            loop {
                thread::sleep(Duration::from_secs(1));
                // if let Ok(ControlMessage::Exit) = rx.try_recv() {
                //     break;
                // }
            }

            stream.pause()?;
        }
        cpal::SampleFormat::U16 => {
            let stream = device.build_output_stream(
                &config.into(),
                move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                    // 检查控制消息
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            ControlMessage::SetFrequency(freq) => {
                                oscillator.set_frequency(freq);
                                println!("设置频率为: {}Hz", freq);
                            }
                            ControlMessage::SetWaveform(waveform) => {
                                println!("切换波形: {:?}", waveform);
                                oscillator.set_waveform(waveform);
                            }
                            ControlMessage::Exit => {}
                        }
                    }

                    // 填充音频数据
                    for sample in data {
                        let f32_sample = oscillator.next_sample() * 0.3;
                        *sample = u16::from_sample(f32_sample);
                    }
                },
                move |err| {
                    eprintln!("音频错误: {}", err);
                },
                None,
            )?;

            stream.play()?;

            loop {
                thread::sleep(Duration::from_secs(1));
                // if let Ok(ControlMessage::Exit) = rx.try_recv() {
                //     break;
                // }
            }

            stream.pause()?;
        }
        _ => unimplemented!(),
    }

    Ok(())
}
