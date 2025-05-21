// +---------------------------------------------------------------------------+
// |                             PM/MA lab skel                                |
// +---------------------------------------------------------------------------+

//! By default, this app prints a "Hello world" message with `defmt`.

#![no_std]
#![no_main]

use embassy_rp::adc::{Config as ConfigAdc, InterruptHandler, Adc, Channel as AdcChannel};
use embassy_rp::pwm::{Config as ConfigPwm, Pwm, SetDutyCycle};
use embassy_rp::gpio::{Level, Output, Pull};
use embassy_rp::{bind_interrupts, config};
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use embassy_sync::channel::{Channel, Receiver, Sender};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use {defmt_rtt as _, panic_probe as _};
use defmt::info;

// Import interrupts definition module
mod irqs;

bind_interrupts!(struct Irqs { ADC_IRQ_FIFO => InterruptHandler; });

enum BuzzerCmd {
    On, Off
}

enum LEDColor {
    Red, Green, Blue, Yellow, Purple
}

static BUZZER_CHANNEL: Channel<CriticalSectionRawMutex, BuzzerCmd, 4> = Channel::new();

const HUM_MAX_VALUE: f32 = 4096.0; // Maximum ADC value for humidity sensor

fn init_pwm_config() -> (ConfigPwm, ConfigPwm, ConfigPwm) {
    let mut config_red: ConfigPwm = Default::default();
    config_red.top = 255; 
    config_red.compare_a = config_red.top;

    let mut config_green: ConfigPwm = Default::default();
    config_green.top = 255;
    config_green.compare_a = config_green.top;

    let mut config_blue: ConfigPwm = Default::default();
    config_blue.top = 255;
    config_blue.compare_a = config_blue.top;

    (config_red, config_green, config_blue)
}

fn compute_humidity(adc_value: u16) -> (u32, u32) {
    let hum_percentage = 100.0 - ((adc_value as f32 / HUM_MAX_VALUE) * 100.0);
    let hum_rounded = (hum_percentage * 100.0) as u32;
    let hum_whole = hum_rounded / 100;
    let hum_fraction = hum_rounded % 100;
    (hum_whole, hum_fraction)
}

fn set_led_color( config_red: &mut ConfigPwm, config_green: &mut ConfigPwm, config_blue: &mut ConfigPwm,
                pwm_red: &mut Pwm, pwm_green: &mut Pwm, pwm_blue: &mut Pwm, color: LEDColor) {
    match color {
        LEDColor::Red => {
            config_red.compare_a = 0;
            config_green.compare_a = config_green.top;
            config_blue.compare_a = config_blue.top;
        }
        LEDColor::Green => {
            config_red.compare_a = config_red.top;
            config_green.compare_a = 0;
            config_blue.compare_a = config_blue.top;
        }
        LEDColor::Blue => {
            config_red.compare_a = config_red.top;
            config_green.compare_a = config_green.top;
            config_blue.compare_a = 0;
        }
        LEDColor::Yellow => {
            config_red.compare_a = config_red.top / 2;
            config_green.compare_a = config_green.top / 2;
            config_blue.compare_a = config_blue.top;
        }
        LEDColor::Purple => {
            config_red.compare_a = config_red.top / 2;
            config_green.compare_a = config_green.top;
            config_blue.compare_a = config_blue.top / 2;
        }
    }

    pwm_red.set_config(config_red);
    pwm_green.set_config(config_green);
    pwm_blue.set_config(config_blue);
}

#[embassy_executor::task]
async fn buzzer_toggle(mut buzzer: Output<'static>) {
    let delay = Duration::from_secs(1);
    let receiver = BUZZER_CHANNEL.receiver();
    let mut toggle = false;

    loop {
        if let Ok(cmd) = receiver.try_receive() {
            match cmd {
                BuzzerCmd::Off => toggle = false,
                BuzzerCmd::On => toggle = true,
            }
        }

        if toggle {
            buzzer.toggle();
            Timer::after(delay / 4).await;
            buzzer.toggle();
        }

        Timer::after(delay * 2).await;
    }
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    // Get a handle to the RP's peripherals.
    let peripherals = embassy_rp::init(Default::default());
    let buzzer = embassy_rp::gpio::Output::new(peripherals.PIN_3, Level::Low);

    // Set up the PWM configuration
    let (mut config_red, mut config_green, mut config_blue) = init_pwm_config();

    // Initialize PWM pins for RGB LED
    let mut pwm_red = Pwm::new_output_a(peripherals.PWM_SLICE5, peripherals.PIN_10, config_red.clone());
    let mut pwm_green = Pwm::new_output_a(peripherals.PWM_SLICE6, peripherals.PIN_12, config_green.clone());
    let mut pwm_blue = Pwm::new_output_a(peripherals.PWM_SLICE7, peripherals.PIN_14, config_blue.clone());

    let mut adc = Adc::new(peripherals.ADC, Irqs, ConfigAdc::default());
    let mut adc_pin = AdcChannel::new_pin(peripherals.PIN_27, Pull::None); 

    let sender = BUZZER_CHANNEL.sender();

    // Background task for buzzer toggle
    _spawner.spawn(buzzer_toggle(buzzer)).unwrap();

    loop {
        // Read ADC value from sensor
        Timer::after(Duration::from_secs(2)).await;

        let adc_value = adc.read(&mut adc_pin).await.unwrap();
        let (hum_whole, hum_fraction) = compute_humidity(adc_value);
        
        // TODO: change this to display to screen when connected
        info!("Humidity: {}.{}%", hum_whole, hum_fraction % 100);

        match hum_whole {
            0..=49 => {
                // Too low, turn on the buzzer and set LED to red
                sender.send(BuzzerCmd::On).await;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Red);
            }
            50..=55 => {
                // Normal to low, turn off the buzzer and set LED to yellow
                sender.send(BuzzerCmd::Off).await;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Yellow);
            }
            56..=70 => {
                // Normal, turn off the buzzer and set LED to green
                sender.send(BuzzerCmd::Off).await;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Green);
            }
            71..=100 => {
                // Too high, turn on the buzzer and set LED to blue
                sender.send(BuzzerCmd::On).await;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Blue);
            }
            _ => {
                // Invalid value, turn on the buzzer and set LED to Purple
                sender.send(BuzzerCmd::On).await;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Purple);
            }
        }
    }

}
