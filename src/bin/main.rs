#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use defmt_rtt as _;
use embassy_executor::Spawner;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::Uart;
use esp_println::println;
use static_cell::StaticCell;

extern crate alloc;

mod logger;
mod port;
mod rng;
mod runtime;

use logger::EspLogger;
use port::EspSerialPort;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {}", info);
    loop {}
}

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    rtt_target::rtt_init_defmt!();

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 73744);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    println!("Embassy initialized!");

    // UART1 for Z-Wave chip communication (GPIO13 RX, GPIO14 TX).
    // UART0 stays on default pins for logging via esp_println.
    let uart_config = esp_hal::uart::Config::default();
    let uart1 = Uart::new(peripherals.UART1, uart_config)
        .unwrap()
        .with_rx(peripherals.GPIO13)
        .with_tx(peripherals.GPIO14)
        .into_async();

    // Serial port binding
    static PORT: StaticCell<EspSerialPort> = StaticCell::new();
    let port = PORT.init(EspSerialPort::new(uart1));

    // Logger (outputs to UART0 via esp_println)
    static LOGGER: StaticCell<EspLogger> = StaticCell::new();
    let logger = LOGGER.init(EspLogger::new(zwave_core::log::Loglevel::Debug));

    // Security keys
    let security_keys = zwave_driver::SecurityKeys::builder()
        .s0_legacy([
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
            0x0F, 0x10,
        ])
        .build();

    // Channels
    let (log_tx, log_rx) = zwave_pal::channel::channel(16);

    // Serial API
    let (serial_api, serial_api_actor, serial_api_adapter) =
        zwave_driver::SerialApi::new(log_tx.clone());

    // Driver
    let (driver, driver_actor, driver_adapter) =
        zwave_driver::Driver::new(&serial_api, log_tx, security_keys);

    // Move into static storage for Embassy task spawning
    static DRIVER_ACTOR: StaticCell<zwave_driver::DriverActor> = StaticCell::new();
    static SERIAL_API_ACTOR: StaticCell<zwave_driver::SerialApiActor> = StaticCell::new();
    static LOG_RX: StaticCell<zwave_driver::LogReceiver> = StaticCell::new();
    static DRIVER_ADAPTER: StaticCell<zwave_driver::DriverAdapter> = StaticCell::new();
    static SERIAL_API_ADAPTER: StaticCell<zwave_driver::SerialApiAdapter> = StaticCell::new();

    let driver_actor = DRIVER_ACTOR.init(driver_actor);
    let serial_api_actor = SERIAL_API_ACTOR.init(serial_api_actor);
    let log_rx = LOG_RX.init(log_rx);
    let driver_adapter = DRIVER_ADAPTER.init(driver_adapter);
    let serial_api_adapter = SERIAL_API_ADAPTER.init(serial_api_adapter);

    // Spawn the Z-Wave runtime tasks
    runtime::spawn_runtime(
        &spawner,
        driver_actor,
        serial_api_actor,
        port,
        logger,
        log_rx,
        driver_adapter,
        serial_api_adapter,
    );

    // Give the ZG23 time to boot
    embassy_time::Timer::after(embassy_time::Duration::from_secs(2)).await;

    println!("Z-Wave runtime spawned, starting controller interview...");

    // Run the controller interview
    let controller = zwave_driver::Controller::new(&driver);
    let controller: zwave_driver::Controller<'_, zwave_driver::Ready> = controller
        .interview()
        .await
        .expect("controller interview failed");

    embassy_time::Timer::after(embassy_time::Duration::from_secs(1)).await;

    let node11 = controller.node(11u8.into()).expect("Node 11 should exist");

    // Keep main alive — the event loop runs as a spawned task
    let mut on: bool = true;
    loop {
        let _ = node11
            .cc_api()
            .basic()
            .set(if on {
                zwave_core::values::LevelSet::Off
            } else {
                zwave_core::values::LevelSet::On
            })
            .await;
        on = !on;
        embassy_time::Timer::after(embassy_time::Duration::from_secs(1)).await;
    }
}
