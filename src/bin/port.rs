use bytes::BytesMut;
use esp_hal::uart::Uart;
use zwave_core::prelude::Serializable;
use zwave_serial::binding::SerialBinding;
use zwave_serial::frame::RawSerialFrame;
use zwave_serial::serialport::FrameCodec;

pub struct EspSerialPort {
    uart: Uart<'static, esp_hal::Async>,
    codec: FrameCodec,
}

impl EspSerialPort {
    pub fn new(uart: Uart<'static, esp_hal::Async>) -> Self {
        Self {
            uart,
            codec: FrameCodec::new(),
        }
    }
}

impl SerialBinding for EspSerialPort {
    async fn write(&mut self, frame: RawSerialFrame) -> zwave_serial::error::Result<()> {
        let mut buf = BytesMut::new();
        frame.serialize(&mut buf);
        self.uart
            .write_async(&buf)
            .await
            .map_err(|e| zwave_serial::error::Error::Io(alloc::format!("UART write: {:?}", e)))?;
        self.uart
            .flush_async()
            .await
            .map_err(|e| zwave_serial::error::Error::Io(alloc::format!("UART flush: {:?}", e)))?;
        Ok(())
    }

    async fn read(&mut self) -> Option<RawSerialFrame> {
        loop {
            if let Some(frame) = self.codec.try_decode() {
                return Some(frame);
            }
            let mut tmp = [0u8; 64];
            match self.uart.read_async(&mut tmp).await {
                Ok(0) => return None,
                Ok(n) => self.codec.push_bytes(&tmp[..n]),
                Err(_) => return None,
            }
        }
    }
}
