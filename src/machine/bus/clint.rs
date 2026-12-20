use crate::machine::bus::{Alignment, Device, LoadError, StoreError};
const LSB_32: u64 = 0xffff_ffff;

pub struct Clint {
    msip: u32,
    mtimecmp: u64,
    mtime: u64,
}

impl Default for Clint {
    fn default() -> Self {
        Clint {
            msip: 0,
            mtimecmp: u64::MAX,
            mtime: 0,
        }
    }
}

impl Clint {
    pub fn tick(&mut self) {
        self.mtime = self.mtime.wrapping_add(1);
    }

    pub fn software_interrupt_pending(&self) -> bool {
        self.msip & 1 != 0
    }

    pub fn timer_interrupt_pending(&self) -> bool {
        self.mtime >= self.mtimecmp
    }
}

impl Device for Clint {
    fn load_u32(&self, addr: u64, _alignment: Alignment) -> Result<u32, LoadError> {
        let val = match addr {
            0x0000 => self.msip,
            0x4000 => self.mtimecmp as u32,
            0x4004 => (self.mtimecmp >> 32) as u32,
            0xbff8 => self.mtime as u32,
            0xbffc => (self.mtime >> 32) as u32,
            _ => 0,
        };
        Ok(val)
    }

    fn store_u32(&mut self, addr: u64, val: u32, _alignment: Alignment) -> Result<(), StoreError> {
        match addr {
            0x0000 => self.msip = val & 1,
            0x4000 => self.mtimecmp = (val as u64) | (self.mtimecmp & LSB_32 << 32),
            0x4004 => self.mtimecmp = (val as u64) << 32 | (self.mtimecmp & LSB_32),
            0xbff8 => self.mtime = (val as u64) | (self.mtime & LSB_32 << 32),
            0xbffc => self.mtime = (val as u64) << 32 | (self.mtime & LSB_32),
            _ => (),
        }
        Ok(())
    }

    fn load_u64(&self, addr: u64, _alignment: Alignment) -> Result<u64, LoadError> {
        let val = match addr {
            0x0000 => self.msip as u64,
            0x4000 => self.mtimecmp,
            0xbff8 => self.mtime,
            _ => 0,
        };
        Ok(val)
    }

    fn store_u64(&mut self, addr: u64, val: u64, _alignment: Alignment) -> Result<(), StoreError> {
        match addr {
            0x0000 => self.msip = val as u32 & 1,
            0x4000 => self.mtimecmp = val,
            0xbff8 => self.mtime = val,
            _ => (),
        }
        Ok(())
    }
}
