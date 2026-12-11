pub const FFLAGS: u64 = 0x1f;

pub const FRM_OFFSET: u8 = 5;

pub const FRM: u64 = 0x7 << FRM_OFFSET;

pub const FCSR: u64 = FFLAGS | FRM;

pub struct Fcsr(u64);

impl Default for Fcsr {
    fn default() -> Self {
        Fcsr(0)
    }
}

impl Fcsr {
    pub fn write_fflags(&mut self, val: u64) {
        let new_fflags = val & FFLAGS;
        self.0 = (self.0 & !FFLAGS) | new_fflags;
    }

    pub fn read_fflags(&self) -> u64 {
        self.0 & FFLAGS
    }

    pub fn write_frm(&mut self, val: u64) {
        let new_frm = val << FRM_OFFSET;
        self.0 = (self.0 & !FRM) | new_frm;
    }

    pub fn read_frm(&self) -> u64 {
        (self.0 & FRM) >> FRM_OFFSET
    }

    pub fn write_fcsr(&mut self, val: u64) {
        self.0 = val & FCSR;
    }

    pub fn read_fcsr(&self) -> u64 {
        self.0 & FCSR
    }
}
