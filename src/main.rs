// +---------------------------------------------------------------------------+
// |                             PM/MA lab skel                                |
// +---------------------------------------------------------------------------+

//! By default, this app prints a "Hello world" message with `defmt`.

#![no_std]
#![no_main]

use embassy_rp::adc::{Config as ConfigAdc, InterruptHandler, Adc, Channel};
use embassy_rp::pwm::{Config as ConfigPwm, Pwm};
use embassy_rp::gpio::{Level, Output, Pull};
use embassy_rp::bind_interrupts;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use {defmt_rtt as _, panic_probe as _};
use defmt::info;

// Import interrupts definition module
mod irqs;

bind_interrupts!(struct Irqs { ADC_IRQ_FIFO => InterruptHandler; });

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

#[embassy_executor::task]
async fn buzzer_toggle(mut buzzer: Output<'static>) {
    let delay = Duration::from_secs(1);
    loop {
        // Buzzer toggle
        Timer::after(delay * 2).await;
        buzzer.toggle();

        Timer::after(delay / 4).await;
        buzzer.toggle();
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
    let mut adc_pin = Channel::new_pin(peripherals.PIN_27, Pull::None); 

    // Background task for buzzer toggle
    _spawner.spawn(buzzer_toggle(buzzer)).unwrap();

    loop {
        // LED off
        config_blue.compare_a = config_blue.top;
        config_red.compare_a = config_red.top;
        config_green.compare_a = config_green.top;

        pwm_red.set_config(&config_red);
        pwm_green.set_config(&config_green);
        pwm_blue.set_config(&config_blue);

        Timer::after(Duration::from_secs(1)).await;

        // RED
        config_red.compare_a = 0;
        pwm_red.set_config(&config_red);

        Timer::after(Duration::from_secs(1)).await;

        // GREEN
        config_red.compare_a = config_red.top;
        config_green.compare_a = 0;
        pwm_green.set_config(&config_green);
        pwm_red.set_config(&config_red);
        Timer::after(Duration::from_secs(1)).await;

        // BLUE
        config_green.compare_a = config_green.top;
        config_blue.compare_a = 0;
        pwm_blue.set_config(&config_blue);
        pwm_green.set_config(&config_green);

        Timer::after(Duration::from_secs(1)).await;

        // YELLOW
        config_red.compare_a = 0;
        config_green.compare_a = 0;
        config_blue.compare_a = config_blue.top;
        pwm_red.set_config(&config_red);
        pwm_green.set_config(&config_green);
        pwm_blue.set_config(&config_blue);

        Timer::after(Duration::from_secs(1)).await;

        // Read ADC value from sensor
        let adv_value = adc.read(&mut adc_pin).await.unwrap();
        info!("ADC value: {}", adv_value);
    }
    
}
