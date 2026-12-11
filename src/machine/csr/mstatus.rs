pub const MIE_OFFSET: u8 = 3;

pub const MIE: u64 = 1 << MIE_OFFSET;

/// [M]Previous Interrupt Enable
pub const MPIE_OFFSET: u8 = 7;

pub const MPIE: u64 = 1 << MPIE_OFFSET;

/// [M]Previous Privilege
pub const MPP_OFFSET: u8 = 11;

pub const MPP_ILLEGAL: u64 = 0b10 << MPP_OFFSET;

pub const MPP: u64 = 0b11 << MPP_OFFSET;

/// [S]Interrupt Enable
pub const SIE_OFFSET: u8 = 1;

pub const SIE: u64 = 1 << SIE_OFFSET;

/// [S]Previous Interrupt Enable
pub const SPIE_OFFSET: u8 = 5;

pub const SPIE: u64 = 1 << SPIE_OFFSET;

/// [S]Previous Privilege
pub const SPP_OFFSET: u8 = 8;

pub const SPP: u64 = 1 << SPP_OFFSET;

/// [U] X-LEN
pub const UXL_OFFSET: u8 = 32;

// hardwire(0b10) => 64 bit U-mode
pub const UXL_VAL: u64 = 0b10 << UXL_OFFSET;

pub const UXL: u64 = 0b11 << UXL_OFFSET;

/// [S] X-LEN
pub const SXL_OFFSET: u8 = 34;

// hardwire(0b10) => 64 bit S-mode
pub const SXL_VAL: u64 = 0b10 << SXL_OFFSET;

pub const SXL: u64 = 0b11 << SXL_OFFSET;

/*
Floating-Point Status.
   Tracks whether f0–f31 are
   - Off (0)
   - Initial (1)
   - Clean (2)
   - Dirty (3)
 */
pub const FS_OFFSET: u64 = 13;

pub const FS_OFF: u64 = 0;

pub const FS_INITIAL: u64 = 0b01 << FS_OFFSET;

pub const FS_CLEAN: u64 = 0b10 << FS_OFFSET;

pub const FS_DIRTY: u64 = 0b11 << FS_OFFSET;

pub const FS: u64 = 0b11 << FS_OFFSET;

// User-Mode extendsion status
pub const XS_OFFSET: u8 = 15;

pub const XS: u64 = 0b11 << XS_OFFSET;

pub const SD_OFFSET: u8 = 63;

pub const SD: u64 = 1 << SD_OFFSET;

pub const WRITEABLE_S_MODE: u64 = SIE | SPIE | SPP | FS;

pub const READABLE_S_MODE: u64 = WRITEABLE_S_MODE | UXL;

pub const WRITEABLE_M_MODE_KEEP_MPP: u64 = WRITEABLE_S_MODE | MIE | MPIE;

pub const WRITEABLE_M_MODE: u64 = WRITEABLE_M_MODE_KEEP_MPP | MPP;

pub const READABLE_M_MODE: u64 = WRITEABLE_M_MODE | SXL | UXL;

pub struct Mstatus(u64);

impl Default for Mstatus {
    fn default() -> Self {
        let val = UXL_VAL | SXL_VAL;
        Self(val)
    }
}

impl Mstatus {
    pub fn write_mstatus(&mut self, val: u64) {
        let mask = if val & MPP == MPP_ILLEGAL {
            WRITEABLE_M_MODE_KEEP_MPP
        } else {
            WRITEABLE_M_MODE
        };
        self.0 = (self.0 & !mask) | (val & mask);
    }

    pub fn read_mstatus(&self) -> u64 {
        let mut val = self.0 & READABLE_M_MODE;
        if self.0 & FS == FS_DIRTY {
            val |= SD;
        }
        val
    }

    pub fn write_sstatus(&mut self, val: u64) {
        self.0 = (self.0 & !WRITEABLE_S_MODE) | (val & WRITEABLE_S_MODE);
    }

    pub fn read_sstatus(&self) -> u64 {
        let mut val = self.0 & READABLE_S_MODE;
        if self.0 & FS == FS_DIRTY {
            val |= SD;
        }
        val
    }

    pub fn is_fp_enabled(&self) -> bool {
        self.0 & FS != FS_OFF
    }

    pub fn set_fp_dirty(&mut self) {
        self.0 = (self.0 & !FS) | FS_DIRTY;
    }
}
