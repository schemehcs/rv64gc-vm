pub const UART_BASE: usize = 0x1000_0000;
const UART_REGISTER_COUNT: usize = 8;
const CLINT_BASE: usize = 0x0200_0000;
const CLINT_MSIP: usize = 0x0000;
const CLINT_MTIMECMP: usize = 0x4000;
const CLINT_MTIME: usize = 0xbff8;

#[derive(Default)]
pub struct Uart {
    line_control: u8,
    divisor_low: u8,
    divisor_high: u8,
    output: Vec<u8>,
}

impl Uart {
    fn register(&self, addr: usize, width: usize) -> Option<usize> {
        let offset = addr.checked_sub(UART_BASE)?;
        if offset < UART_REGISTER_COUNT && width == 1 {
            Some(offset)
        } else {
            None
        }
    }

    pub fn read(&self, addr: usize, width: usize) -> Option<u64> {
        let offset = self.register(addr, width)?;
        let value = match offset {
            0 if self.line_control & 0x80 != 0 => self.divisor_low,
            0 => 0,
            1 if self.line_control & 0x80 != 0 => self.divisor_high,
            5 => 0x60,
            _ => 0,
        };
        Some(value as u64)
    }

    pub fn write(&mut self, addr: usize, width: usize, value: u64) -> bool {
        let Some(offset) = self.register(addr, width) else {
            return false;
        };
        let value = value as u8;
        match offset {
            0 if self.line_control & 0x80 != 0 => self.divisor_low = value,
            0 => self.output.push(value),
            1 if self.line_control & 0x80 != 0 => self.divisor_high = value,
            3 => self.line_control = value,
            _ => {}
        }
        true
    }

    pub fn output(&self) -> &[u8] {
        &self.output
    }
}

pub struct Clint {
    msip: u32,
    mtimecmp: u64,
}

impl Default for Clint {
    fn default() -> Self {
        Self {
            msip: 0,
            mtimecmp: u64::MAX,
        }
    }
}

impl Clint {
    fn read_register(addr: usize, base_offset: usize, width: usize, value: u64) -> Option<u64> {
        let offset = addr.checked_sub(CLINT_BASE)?;
        let end = offset.checked_add(width)?;
        if !matches!(width, 4 | 8) || offset < base_offset || end > base_offset + 8 {
            return None;
        }
        let shift = (offset - base_offset) * 8;
        Some(
            (value >> shift)
                & if width == 4 {
                    u32::MAX as u64
                } else {
                    u64::MAX
                },
        )
    }

    fn write_register(
        addr: usize,
        base_offset: usize,
        width: usize,
        current: u64,
        value: u64,
    ) -> Option<u64> {
        let offset = addr.checked_sub(CLINT_BASE)?;
        let end = offset.checked_add(width)?;
        if !matches!(width, 4 | 8) || offset < base_offset || end > base_offset + 8 {
            return None;
        }
        let shift = (offset - base_offset) * 8;
        let mask = if width == 4 {
            (u32::MAX as u64) << shift
        } else {
            u64::MAX
        };
        Some((current & !mask) | ((value << shift) & mask))
    }

    pub fn read(&self, addr: usize, width: usize, cycles: u64) -> Option<u64> {
        let offset = addr.checked_sub(CLINT_BASE)?;
        if offset == CLINT_MSIP && width == 4 {
            return Some(self.msip as u64);
        }
        Self::read_register(addr, CLINT_MTIMECMP, width, self.mtimecmp)
            .or_else(|| Self::read_register(addr, CLINT_MTIME, width, cycles))
    }

    pub fn write(&mut self, addr: usize, width: usize, value: u64) -> bool {
        let Some(offset) = addr.checked_sub(CLINT_BASE) else {
            return false;
        };
        if offset == CLINT_MSIP && width == 4 {
            self.msip = value as u32 & 1;
            return true;
        }
        if let Some(new_value) =
            Self::write_register(addr, CLINT_MTIMECMP, width, self.mtimecmp, value)
        {
            self.mtimecmp = new_value;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{Clint, UART_BASE, Uart};

    #[test]
    fn uart_suppresses_divisor_writes_and_reports_transmitter_ready() {
        let mut uart = Uart::default();
        uart.write(UART_BASE + 3, 1, 0x80);
        uart.write(UART_BASE, 1, 0x02);
        uart.write(UART_BASE + 3, 1, 0x03);
        uart.write(UART_BASE, 1, b'X' as u64);

        assert_eq!(uart.read(UART_BASE + 5, 1), Some(0x60));
        assert_eq!(uart.read(UART_BASE, 4), None);
        assert_eq!(uart.output(), b"X");
    }

    #[test]
    fn clint_exposes_mtime_and_accepts_time_compare_writes() {
        let mut clint = Clint::default();

        assert_eq!(clint.read(0x0200_bff8, 8, 42), Some(42));
        assert!(clint.write(0x0200_4000, 8, 100));
        assert_eq!(clint.read(0x0200_4000, 8, 42), Some(100));
    }
}
