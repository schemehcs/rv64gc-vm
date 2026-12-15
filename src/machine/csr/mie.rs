pub const MEIE: u64 = 0x800;
pub const MTIE: u64 = 0x80;
pub const MSIE: u64 = 0x8;

pub const SEIE: u64 = 0x200;
pub const STIE: u64 = 0x20;
pub const SSIE: u64 = 0x2;

pub const SIE: u64 = SEIE | STIE | SSIE;
pub const MIE: u64 = MEIE | MTIE | MSIE | SIE;

pub struct Mie(u64);

impl Default for Mie {
    fn default() -> Self {
        Mie(0)
    }
}

impl Mie {
    pub fn read_mie(&self) -> u64 {
        self.0 & MIE
    }

    pub fn write_mie(&mut self, val: u64) {
        self.0 = val & MIE;
    }

    pub fn read_sie(&self) -> u64 {
        self.0 & SIE
    }

    pub fn write_sie(&mut self, val: u64) {
        self.0 = (self.0 & !SIE) | (val & SIE);
    }
}
