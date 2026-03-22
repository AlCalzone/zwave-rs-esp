use zwave_pal::rng::register_custom_getrandom;

fn esp32s3_getrandom(buf: &mut [u8]) -> Result<(), zwave_pal::rng::Error> {
    // ESP32-S3 hardware RNG data register (WDEV).
    // This is the same register that esp_hal::rng::Rng reads internally.
    const RNG_DATA_REG: *const u32 = 0x6003_5110 as *const u32;

    for chunk in buf.chunks_mut(4) {
        // Safety: The RNG register returns a new random value on each read
        // and is available after esp_hal::init() has been called.
        let random = unsafe { core::ptr::read_volatile(RNG_DATA_REG) };
        let bytes = random.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    Ok(())
}

register_custom_getrandom!(esp32s3_getrandom);
