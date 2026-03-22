use crate::logger::EspLogger;
use crate::port::EspSerialPort;
use embassy_executor::Spawner;
use zwave_driver::{
    DriverActor, DriverAdapter, DriverInput, LogReceiver, SerialApiActor, SerialApiAdapter,
    SerialApiEvent,
};
use zwave_logging::Logger;
use zwave_serial::binding::SerialBinding;
use zwave_serial::frame::RawSerialFrame;

#[embassy_executor::task]
async fn driver_actor_task(actor: &'static mut DriverActor) {
    actor.run().await;
}

#[embassy_executor::task]
async fn serial_api_actor_task(actor: &'static mut SerialApiActor) {
    actor.run().await;
}

#[embassy_executor::task]
async fn event_loop_task(
    port: &'static mut EspSerialPort,
    logger: &'static mut EspLogger,
    log_rx: &'static mut LogReceiver,
    driver_adapter: &'static mut DriverAdapter,
    serial_api_adapter: &'static mut SerialApiAdapter,
) {
    loop {
        zwave_pal::select_biased! {
            // If there is something to read from the serial port, handle it first.
            serial_in = port.read() => {
                let Some(frame) = serial_in else {
                    break;
                };
                if !forward_serial_frame(serial_api_adapter, frame) {
                    break;
                }
            },
            // If the serial API has something to transmit, do that before handling events.
            serial_out = serial_api_adapter.serial_out.recv() => {
                let Some(frame) = serial_out else {
                    break;
                };
                if port.write(frame).await.is_err() {
                    break;
                }
            },
            // Pass pending events from the serial API to the driver.
            event_rx = serial_api_adapter.event_rx.recv() => {
                let Some(event) = event_rx else {
                    break;
                };
                match event {
                    SerialApiEvent::Unsolicited { command } => {
                        if !forward_unsolicited(driver_adapter, command) {
                            break;
                        }
                    }
                }
            },
            // And finally if there is something to log, do that.
            log = log_rx.recv() => {
                let Some((log, level)) = log else {
                    break;
                };
                logger.log(log, level);
            }
        }
    }
}

fn forward_serial_frame(serial_api_adapter: &mut SerialApiAdapter, frame: RawSerialFrame) -> bool {
    match serial_api_adapter.serial_in.try_send(frame) {
        Ok(()) => true,
        Err(err) if err.is_disconnected() => false,
        Err(_) => panic!("failed to forward frame to serial API"),
    }
}

fn forward_unsolicited(
    driver_adapter: &mut DriverAdapter,
    command: zwave_serial::command::Command,
) -> bool {
    match driver_adapter
        .input_tx
        .try_send(DriverInput::Unsolicited { command })
    {
        Ok(()) => true,
        Err(err) if err.is_disconnected() => false,
        Err(_) => panic!("failed to forward unsolicited command to driver"),
    }
}

pub fn spawn_runtime(
    spawner: &Spawner,
    driver_actor: &'static mut DriverActor,
    serial_api_actor: &'static mut SerialApiActor,
    port: &'static mut EspSerialPort,
    logger: &'static mut EspLogger,
    log_rx: &'static mut LogReceiver,
    driver_adapter: &'static mut DriverAdapter,
    serial_api_adapter: &'static mut SerialApiAdapter,
) {
    spawner.spawn(driver_actor_task(driver_actor)).unwrap();
    spawner
        .spawn(serial_api_actor_task(serial_api_actor))
        .unwrap();
    spawner
        .spawn(event_loop_task(
            port,
            logger,
            log_rx,
            driver_adapter,
            serial_api_adapter,
        ))
        .unwrap();
}
