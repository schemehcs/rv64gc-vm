pub const MEIP: u64 = 0x800;
pub const SEIP: u64 = 0x200;
pub const MTIP: u64 = 0x80;
pub const STIP: u64 = 0x20;
pub const MSIP: u64 = 0x8;
pub const SSIP: u64 = 0x2;

pub const WRITABLE_S_MODE: u64 = SSIP;
pub const READABLE_S_MODE: u64 = SEIP | STIP | WRITABLE_S_MODE;
pub const WRITABLE_M_MODE: u64 = READABLE_S_MODE;
pub const READABLE_M_MODE: u64 = MEIP | MTIP | MSIP | WRITABLE_M_MODE;

pub struct Mip(u64);

impl Default for Mip {
    fn default() -> Self {
        Mip(0)
    }
}

impl Mip {
    pub fn read_mip(&self) -> u64 {
        self.0 & READABLE_M_MODE
    }

    pub fn write_mip(&mut self, val: u64) {
        self.0 = val & WRITABLE_M_MODE;
    }

    pub fn read_sip(&self) -> u64 {
        self.0 & READABLE_S_MODE
    }

    pub fn write_sip(&mut self, val: u64) {
        self.0 = (self.0 & !WRITABLE_S_MODE) | (val & WRITABLE_S_MODE);
    }
}
