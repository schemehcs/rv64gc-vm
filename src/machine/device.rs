use std::collections::VecDeque;

pub const UART_BASE: usize = 0x1000_0000;
const UART_REGISTER_COUNT: usize = 8;
const CLINT_BASE: usize = 0x0200_0000;
const CLINT_MSIP: usize = 0x0000;
const CLINT_MTIMECMP: usize = 0x4000;
const CLINT_MTIME: usize = 0xbff8;
const PLIC_BASE: usize = 0x0c00_0000;
const PLIC_UART_SOURCE: usize = 10;

pub struct Uart {
    line_control: u8,
    modem_control: u8,
    divisor_low: u8,
    divisor_high: u8,
    interrupt_enable: u8,
    fifo_control: u8,
    scratch: u8,
    transmit_interrupt_pending: bool,
    receive: VecDeque<u8>,
    output: Vec<u8>,
}

impl Default for Uart {
    fn default() -> Self {
        Self {
            line_control: 0,
            modem_control: 0,
            divisor_low: 0,
            divisor_high: 0,
            interrupt_enable: 0,
            fifo_control: 0,
            scratch: 0,
            transmit_interrupt_pending: false,
            receive: VecDeque::new(),
            output: Vec::new(),
        }
    }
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

    pub fn read(&mut self, addr: usize, width: usize) -> Option<u64> {
        let offset = self.register(addr, width)?;
        let value = match offset {
            0 if self.line_control & 0x80 != 0 => self.divisor_low,
            0 => self.receive.pop_front().unwrap_or(0),
            1 if self.line_control & 0x80 != 0 => self.divisor_high,
            1 => self.interrupt_enable,
            2 => self.interrupt_identification(),
            3 => self.line_control,
            4 => self.modem_control,
            5 => 0x60 | if self.receive.is_empty() { 0 } else { 1 },
            6 => 0,
            7 => self.scratch,
            _ => unreachable!(),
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
            0 => {
                self.output.push(value);
                self.transmit_interrupt_pending = self.interrupt_enable & 0x02 != 0;
            }
            1 if self.line_control & 0x80 != 0 => self.divisor_high = value,
            1 => {
                self.interrupt_enable = value & 0x0f;
                self.transmit_interrupt_pending = self.interrupt_enable & 0x02 != 0;
            }
            2 => {
                self.fifo_control = value;
                if value & 0x02 != 0 {
                    self.receive.clear();
                }
            }
            3 => self.line_control = value,
            4 => self.modem_control = value,
            7 => self.scratch = value,
            _ => {}
        }
        true
    }

    fn interrupt_identification(&mut self) -> u8 {
        let mut value = if self.interrupt_enable & 1 != 0 && !self.receive.is_empty() {
            0x04
        } else if self.interrupt_enable & 0x02 != 0 && self.transmit_interrupt_pending {
            self.transmit_interrupt_pending = false;
            0x02
        } else {
            0x01
        };
        if self.fifo_control & 1 != 0 {
            value |= 0xc0;
        }
        value
    }

    pub fn receive_byte(&mut self, byte: u8) {
        let capacity = if self.fifo_control & 1 != 0 { 16 } else { 1 };
        if self.receive.len() < capacity {
            self.receive.push_back(byte);
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        (self.interrupt_enable & 1 != 0 && !self.receive.is_empty())
            || (self.interrupt_enable & 0x02 != 0 && self.transmit_interrupt_pending)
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

    pub fn software_interrupt_pending(&self) -> bool {
        self.msip & 1 != 0
    }

    pub fn timer_interrupt_pending(&self, cycles: u64) -> bool {
        cycles >= self.mtimecmp
    }
}

pub struct Plic {
    priorities: [u32; PLIC_UART_SOURCE + 1],
    enables: [u32; 2],
    thresholds: [u32; 2],
    pending: bool,
    in_service_context: Option<usize>,
}

impl Default for Plic {
    fn default() -> Self {
        Self {
            priorities: [0; PLIC_UART_SOURCE + 1],
            enables: [0; 2],
            thresholds: [0; 2],
            pending: false,
            in_service_context: None,
        }
    }
}

impl Plic {
    fn context_for_offset(offset: usize, base: usize, stride: usize) -> Option<(usize, usize)> {
        let relative = offset.checked_sub(base)?;
        let context = relative / stride;
        (context < 2).then_some((context, relative % stride))
    }

    fn claim(&mut self, context: usize) -> u32 {
        let source = PLIC_UART_SOURCE;
        if self.pending
            && self.in_service_context.is_none()
            && self.enables[context] & (1 << source) != 0
            && self.priorities[source] > self.thresholds[context]
        {
            self.pending = false;
            self.in_service_context = Some(context);
            source as u32
        } else {
            0
        }
    }

    pub fn read(&mut self, addr: usize, width: usize) -> Option<u64> {
        let offset = addr.checked_sub(PLIC_BASE)?;
        if width != 4 || offset & 0x3 != 0 {
            return None;
        }
        if (4..0x1000).contains(&offset) {
            let source = offset / 4;
            return Some(self.priorities.get(source).copied().unwrap_or(0) as u64);
        }
        if offset == 0x1000 {
            return Some(if self.pending {
                1 << PLIC_UART_SOURCE
            } else {
                0
            });
        }
        if let Some((context, register)) = Self::context_for_offset(offset, 0x2000, 0x80)
            && register == 0
        {
            return Some(self.enables[context] as u64);
        }
        if let Some((context, register)) = Self::context_for_offset(offset, 0x20_0000, 0x1000) {
            return match register {
                0 => Some(self.thresholds[context] as u64),
                4 => Some(self.claim(context) as u64),
                _ => None,
            };
        }
        None
    }

    pub fn write(&mut self, addr: usize, width: usize, value: u64) -> bool {
        let Some(offset) = addr.checked_sub(PLIC_BASE) else {
            return false;
        };
        if width != 4 || offset & 0x3 != 0 {
            return false;
        }
        if (4..0x1000).contains(&offset) {
            let source = offset / 4;
            if let Some(priority) = self.priorities.get_mut(source) {
                *priority = (value as u32) & 7;
                return true;
            }
        }
        if offset == 0x1000 {
            return true;
        }
        if let Some((context, register)) = Self::context_for_offset(offset, 0x2000, 0x80)
            && register == 0
        {
            self.enables[context] = value as u32;
            return true;
        }
        if let Some((context, register)) = Self::context_for_offset(offset, 0x20_0000, 0x1000) {
            match register {
                0 => {
                    self.thresholds[context] = (value as u32) & 7;
                    return true;
                }
                4 if self.in_service_context == Some(context)
                    && value as usize == PLIC_UART_SOURCE =>
                {
                    self.in_service_context = None;
                    return true;
                }
                4 => return true,
                _ => {}
            }
        }
        false
    }

    pub fn update_uart_interrupt(&mut self, asserted: bool) {
        if asserted && self.in_service_context.is_none() {
            self.pending = true;
        } else if !asserted {
            self.pending = false;
        }
    }

    pub fn external_interrupts(&self) -> (bool, bool) {
        let source_enabled = self.pending
            && self.priorities[PLIC_UART_SOURCE] > self.thresholds[0]
            && self.enables[0] & (1 << PLIC_UART_SOURCE) != 0;
        let supervisor_enabled = self.pending
            && self.priorities[PLIC_UART_SOURCE] > self.thresholds[1]
            && self.enables[1] & (1 << PLIC_UART_SOURCE) != 0;
        (source_enabled, supervisor_enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::{Clint, PLIC_UART_SOURCE, Plic, UART_BASE, Uart};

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

    #[test]
    fn uart_receive_interrupt_is_claimed_and_completed_through_plic() {
        let mut uart = Uart::default();
        let mut plic = Plic::default();
        uart.write(UART_BASE + 2, 1, 0x01);
        uart.write(UART_BASE + 1, 1, 0x01);
        uart.receive_byte(b'A');
        plic.write(0x0c00_0028, 4, 1);
        plic.write(0x0c00_2080, 4, 1 << PLIC_UART_SOURCE);
        plic.write(0x0c20_1000, 4, 0);
        plic.update_uart_interrupt(uart.interrupt_pending());

        assert_eq!(plic.external_interrupts(), (false, true));
        assert_eq!(plic.read(0x0c20_1004, 4), Some(PLIC_UART_SOURCE as u64));
        assert_eq!(uart.read(UART_BASE, 1), Some(b'A' as u64));
        plic.write(0x0c20_1004, 4, PLIC_UART_SOURCE as u64);
        plic.update_uart_interrupt(uart.interrupt_pending());
        assert_eq!(plic.external_interrupts(), (false, false));
    }

    #[test]
    fn uart_transmit_interrupt_reasserts_when_the_transmitter_is_empty() {
        let mut uart = Uart::default();
        uart.write(UART_BASE + 2, 1, 0x01);
        uart.write(UART_BASE + 1, 1, 0x02);

        assert!(uart.interrupt_pending());
        assert_eq!(uart.read(UART_BASE + 2, 1), Some(0xc2));
        assert!(!uart.interrupt_pending());

        uart.write(UART_BASE, 1, b'X' as u64);
        assert_eq!(uart.output(), b"X");
        assert!(uart.interrupt_pending());
        assert_eq!(uart.read(UART_BASE + 2, 1), Some(0xc2));
        assert!(!uart.interrupt_pending());
    }
}
