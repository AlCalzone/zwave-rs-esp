extern crate alloc;

use alloc::format;
use zwave_core::log::{Loglevel, NormalizeLogPayload};
use zwave_logging::{Direction, LogInfo, Logger};

pub struct EspLogger {
    level: Loglevel,
}

impl EspLogger {
    pub fn new(level: Loglevel) -> Self {
        Self { level }
    }
}

impl Logger for EspLogger {
    fn log(&mut self, log: LogInfo, level: Loglevel) {
        if level > self.level {
            return;
        }

        let direction = match log.direction {
            Direction::None => " ",
            Direction::Inbound => "<<",
            Direction::Outbound => ">>",
        };

        let mut tags = alloc::string::String::new();
        if let Some(primary) = &log.primary_tags {
            for tag in primary {
                tags.push('[');
                tags.push_str(tag);
                tags.push_str("] ");
            }
        }

        let normalized = log.payload.normalize(0);
        let first_line = normalized
            .lines
            .first()
            .map(|l| l.as_ref())
            .unwrap_or("");

        let secondary = log
            .secondary_tag
            .as_ref()
            .map(|t| format!(" ({})", t))
            .unwrap_or_default();

        esp_println::println!(
            "{} {} {} {}{}{}",
            log.timestamp,
            log.label,
            direction,
            tags,
            first_line,
            secondary
        );

        for line in normalized.lines.iter().skip(1) {
            esp_println::println!("  {}", line);
        }
    }

    fn log_level(&self) -> Loglevel {
        self.level
    }

    fn set_log_level(&mut self, level: Loglevel) {
        self.level = level;
    }
}
