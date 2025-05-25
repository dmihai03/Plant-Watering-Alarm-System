#![no_std]
#![no_main]

use embassy_rp::adc::{Config as ConfigAdc, InterruptHandler, Adc, Channel as AdcChannel};
use embassy_rp::pwm::{Config as ConfigPwm, Pwm};
use embassy_rp::gpio::{Level, Pull};
use embassy_rp::bind_interrupts;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer, Delay};
use {defmt_rtt as _, panic_probe as _};
use embassy_rp::i2c::{I2c, InterruptHandler as I2CInterruptHandler, Config as I2cConfig};
use embassy_rp::peripherals::{I2C1, I2C0};
use lcd_lcm1602_i2c::sync_lcd as lcd_i2c;
use core::fmt::Write;
use bmp180_embedded_hal as bmp180;

// Import interrupts definition module
mod irqs;

enum LEDColor {
    Red, Green, Blue, Yellow
}

// Maximum ADC value for humidity sensor
const HUM_MAX_VALUE: f32 = 4096.0;

// I2C address for the LCD
const LCD_ADDRESS: u8 = 0x27;

bind_interrupts!(struct Irqs { ADC_IRQ_FIFO => InterruptHandler; });
bind_interrupts!(struct I2c0Irqs { I2C0_IRQ => I2CInterruptHandler<I2C0>; });
bind_interrupts!(struct I2c1Irqs { I2C1_IRQ => I2CInterruptHandler<I2C1>; });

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

fn compute_humidity(adc_value: u16) -> f32 {
    let hum_percentage = 100.0 - ((adc_value as f32 / HUM_MAX_VALUE) * 100.0);
    // let hum_rounded = (hum_percentage * 100.0) as u32;
    // let hum_whole = hum_rounded / 100;
    // let hum_fraction = hum_rounded % 10;
    // (hum_whole, hum_fraction)
    hum_percentage
}

fn set_led_color( config_red: &mut ConfigPwm, config_green: &mut ConfigPwm, config_blue: &mut ConfigPwm, pwm_red: &mut Pwm, pwm_green: &mut Pwm, pwm_blue: &mut Pwm, color: LEDColor) {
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
    }

    pwm_red.set_config(config_red);
    pwm_green.set_config(config_green);
    pwm_blue.set_config(config_blue);
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    // Get a handle to the RP's peripherals.
    let peripherals = embassy_rp::init(Default::default());
    let mut buzzer = embassy_rp::gpio::Output::new(peripherals.PIN_3, Level::Low);
    let mut buzzer_toggle = false;

    // Set up the PWM configuration
    let (mut config_red, mut config_green, mut config_blue) = init_pwm_config();

    // Initialize PWM pins for RGB LED
    let mut pwm_red = Pwm::new_output_a(peripherals.PWM_SLICE5, peripherals.PIN_10, config_red.clone());
    let mut pwm_green = Pwm::new_output_a(peripherals.PWM_SLICE6, peripherals.PIN_12, config_green.clone());
    let mut pwm_blue = Pwm::new_output_a(peripherals.PWM_SLICE7, peripherals.PIN_14, config_blue.clone());

    // Set up the ADC for humidity sensor
    let mut adc = Adc::new(peripherals.ADC, Irqs, ConfigAdc::default());
    let mut adc_pin = AdcChannel::new_pin(peripherals.PIN_27, Pull::None);
    // Give sensor voltage only when reading
    let mut adc_toggle = embassy_rp::gpio::Output::new(peripherals.PIN_26, Level::Low);

    // Set up the LCD I2C interface
    let sda_lcd = peripherals.PIN_6;
    let scl_lcd = peripherals.PIN_7;
    let mut i2c_lcd = I2c::new_async(peripherals.I2C1, scl_lcd, sda_lcd, I2c1Irqs, I2cConfig::default());
    let mut delay_lcd = Delay;

    // Initialize the LCD
    let res = lcd_i2c::Lcd::new(&mut i2c_lcd, &mut delay_lcd)
        .with_address(LCD_ADDRESS)
        .with_cursor_on(false)
        .with_rows(2)
        .init();

    if res.is_err() {
        panic!("LCD initialization failed");
    }

    let mut lcd = res.unwrap();

    // Set up the I2C for BMP180 sensor
    let sda_bmp = peripherals.PIN_16;
    let scl_bmp = peripherals.PIN_17;
    let i2c_bmp = I2c::new_async(peripherals.I2C0, scl_bmp, sda_bmp, I2c0Irqs, I2cConfig::default());

    // Initialize the BMP180 sensor
    let mut bmp = bmp180::asynch::UninitBMP180::builder(i2c_bmp, Delay {})
                .mode(bmp180::Mode::Standard)
                .build()
                .initialize()
                .await.unwrap();

    loop {
        // Turn on humidity sensor
        adc_toggle.set_high();
        // Wait for the sensor to turn on
        Timer::after(Duration::from_millis(250)).await;
        
        // Read humidity
        let adc_value = adc.read(&mut adc_pin).await.unwrap();
        // let (hum_whole, hum_fraction) = compute_humidity(adc_value);
        let hum_percentage = compute_humidity(adc_value);

        // Turn off humidity sensor
        adc_toggle.set_low();

        // Read temperature and pressure
        bmp.update().await.unwrap();

        let temperature = bmp.temperature_celsius();
        let pressure = bmp.pressure() as f32 / 100000.0f32;

        // Clear the LCD
        lcd.clear().ok();
        
        // Display humidity on LCD
        lcd.set_cursor(0, 0).unwrap();
        lcd.write_str("H:").unwrap();
        
        let mut s: heapless::String<32> = heapless::String::new();
        write!(&mut s, "{:.01}%", hum_percentage).unwrap();
        lcd.write_str(&s).unwrap();

        // Display temperature on LCD
        lcd.set_cursor(0, 9).unwrap();
        lcd.write_str("T:").unwrap();

        s.clear();
        write!(&mut s, "{:.01}C", temperature).unwrap();
        lcd.write_str(&s).unwrap();

        // Display pressure on LCD
        lcd.set_cursor(1, 2).unwrap();
        lcd.write_str("P:").unwrap();

        s.clear();
        write!(&mut s, "{:.05}hPa", pressure).unwrap();
        lcd.write_str(&s).unwrap();

        // Toggle buzzer if needed
        if buzzer_toggle {
            buzzer.set_high();
            Timer::after(Duration::from_millis(250)).await;
            buzzer.set_low();
        }

        // Get the whole part of the humidity percentage
        match hum_percentage as u32 {
            0..=40 => {
                // Too low, turn on the buzzer and set LED to red
                buzzer_toggle = true;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Red);
            }
            41..=50 => {
                // Normal to low, turn off the buzzer and set LED to yellow, marking the plant has to be watered soon
                buzzer_toggle = false;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Yellow);
            }
            51..=75 => {
                // Normal, turn off the buzzer and set LED to green
                buzzer_toggle = false;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Green);
            }
            76.. => {
                // Too high, turn on the buzzer and set LED to blue
                buzzer_toggle = true;
                set_led_color(&mut config_red, &mut config_green, &mut config_blue, &mut pwm_red, &mut pwm_green, &mut pwm_blue, LEDColor::Blue);
            }
        }

        // Wait for a while before the next reading
        Timer::after(Duration::from_secs(2)).await;
    }
}
