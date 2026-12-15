use crate::machine::{
    csr::flag::{Field, Flag},
    mode::Mode,
};

const MIE: Field = (1 << 3, 3);

/// [M]Previous Interrupt Enable
const MPIE: Field = (1 << 7, 7);

/// [M]Previous Privilege
const MPP_ILLEGAL: u64 = 0b10 << 11;

const MPP: Field = (0b11 << 11, 11);

/// [S]Interrupt Enable
const SIE: Field = (1 << 1, 1);

/// [S]Previous Interrupt Enable
const SPIE: Field = (1 << 5, 5);

/// [S]Previous Privilege
const SPP: Field = (0b11 << 8, 8);

/// [U] X-LEN
// hardwire(0b10) => 64 bit U-mode
const UXL_VAL: u64 = 0b10 << 32;

const UXL: Field = (0b11 << 32, 32);

// hardwire(0b10) => 64 bit S-mode
const SXL_VAL: u64 = 0b10 << 34;

const SXL: Field = (0b11 << 34, 34);

/*
Floating-Point Status.
   Tracks whether f0–f31 are
   - Off (0)
   - Initial (1)
   - Clean (2)
   - Dirty (3)
 */
const FS_OFF: u64 = 0;
/*
const FS_INITIAL: u64 = 0b01 << 13;
const FS_CLEAN: u64 = 0b10 << 13;
*/
const FS_DIRTY: u64 = 0b11 << 13;

const FS: Field = (0b11 << 13, 13);

// User-Mode extendsion status
//const XS: Field = (0b11 << 15, 15);

const SD: Field = (1 << 63, 63);

const MPRV: Field = (1 << 17, 17);

const SUM: Field = (1 << 18, 18);

const MXR: Field = (1 << 19, 19);

const TVM: Field = (1 << 20, 20);

const TW: Field = (1 << 21, 21);

const TSR: Field = (1 << 22, 22);

pub const WRITEABLE_S_MODE: u64 = SIE.0 | SPIE.0 | SPP.0 | FS.0 | SUM.0 | MXR.0;

pub const READABLE_S_MODE: u64 = WRITEABLE_S_MODE | UXL.0;

pub const WRITEABLE_M_MODE_KEEP_MPP: u64 =
    WRITEABLE_S_MODE | MIE.0 | MPIE.0 | MPRV.0 | TVM.0 | TW.0 | TSR.0;

pub const WRITEABLE_M_MODE: u64 = WRITEABLE_M_MODE_KEEP_MPP | MPP.0;

pub const READABLE_M_MODE: u64 = WRITEABLE_M_MODE | SXL.0 | UXL.0;

pub struct Mstatus(u64);

impl Default for Mstatus {
    fn default() -> Self {
        let val = UXL_VAL | SXL_VAL;
        Self(val)
    }
}

impl Flag for Mstatus {
    fn get(&self) -> u64 {
        self.0
    }

    fn set(&mut self, val: u64) {
        self.0 = val;
    }
}

impl Mstatus {
    pub fn write_mstatus(&mut self, val: u64) {
        let mask = if val & MPP.0 == MPP_ILLEGAL {
            WRITEABLE_M_MODE_KEEP_MPP
        } else {
            WRITEABLE_M_MODE
        };
        self.0 = (self.0 & !mask) | (val & mask);
    }

    pub fn read_mstatus(&self) -> u64 {
        let mut val = self.0 & READABLE_M_MODE;
        if self.0 & FS.0 == FS_DIRTY {
            val |= SD.0;
        }
        val
    }

    pub fn write_sstatus(&mut self, val: u64) {
        self.0 = (self.0 & !WRITEABLE_S_MODE) | (val & WRITEABLE_S_MODE);
    }

    pub fn read_sstatus(&self) -> u64 {
        let mut val = self.0 & READABLE_S_MODE;
        if self.0 & FS.0 == FS_DIRTY {
            val |= SD.0;
        }
        val
    }

    pub fn is_fp_enabled(&self) -> bool {
        self.0 & FS.0 != FS_OFF
    }

    pub fn set_fp_dirty(&mut self) {
        self.0 = (self.0 & !FS.0) | FS_DIRTY;
    }

    pub fn strap(&mut self, mode: Mode) {
        // save spp <- mode
        self.set_field(SPP, mode as u64);
        // save spie <- sie
        self.copy_field(SPIE, SIE);
        // sie <- 0
        self.clear_field(SIE);
    }

    pub fn sret(&mut self) -> Mode {
        let spp = self.get_field(SPP) as u8;
        let prev_mode = Mode::from(spp);
        // sie <- spie
        self.copy_field(SIE, SPIE);
        // spie <- 1
        self.set_field(SPIE, 1);
        // spp = user
        self.set_field(SPP, Mode::User as u64);
        if prev_mode != Mode::Machine {
            self.clear_field(MPRV);
        }
        prev_mode
    }

    pub fn mtrap(&mut self, mode: Mode) {
        // save mpp <- mode
        self.set_field(MPP, mode as u64);
        // mpie <- mie
        self.copy_field(MPIE, MIE);
        // mie <- 0
        self.clear_field(MIE);
    }

    pub fn mret(&mut self) -> Mode {
        let mpp = self.get_field(MPP) as u8;
        let prev_mode = Mode::from(mpp);
        // sie <- spie
        self.copy_field(MIE, MPIE);
        // spie <- 1
        self.set_field(MPIE, 1);
        // mpp = user
        self.set_field(MPP, Mode::User as u64);
        if prev_mode != Mode::Machine {
            self.clear_field(MPRV);
        }
        prev_mode
    }

    pub fn get_tsr(&self) -> u64 {
        self.get_field(TSR)
    }

    pub fn get_tvm(&self) -> u64 {
        self.get_field(TVM)
    }
}
