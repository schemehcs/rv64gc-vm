use crate::machine::mode::Mode;
use crate::machine::flag::{Field, Flag};
const MIE: Field = Field::new(1, 3);
/// [M]Previous Interrupt Enable
const MPIE: Field = Field::new(1, 7);
/// [M]Previous Privilege
const MPP_ILLEGAL: u64 = 0b10;
const MPP: Field = Field::new(2, 11);
/// [S]Interrupt Enable
const SIE: Field = Field::new(1, 1);
/// [S]Previous Interrupt Enable
const SPIE: Field = Field::new(1, 5);
/// [S]Previous Privilege
const SPP: Field = Field::new(2, 8);
/// [U] X-LEN
// hardwire(0b10) => 64 bit U-mode
const UXL_VAL: u64 = 0b10 << 32;
const UXL: Field = Field::new(2, 32);
// hardwire(0b10) => 64 bit S-mode
const SXL_VAL: u64 = 0b10 << 34;
const SXL: Field = Field::new(2, 34);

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
const FS_DIRTY: u64 = 0b11;
const FS: Field = Field::new(2, 13);
// User-Mode extendsion status
//const XS: Field = (0b11 << 15, 15);
const SD: Field = Field::new(1, 63);
const MPRV: Field = Field::new(1, 17);
const SUM: Field = Field::new(1, 18);
const MXR: Field = Field::new(1, 19);
const TVM: Field = Field::new(1, 20);
const TW: Field = Field::new(1, 21);
const TSR: Field = Field::new(1, 22);
const WRITEABLE_S_MODE: Field = Field::combine(&[SIE, SPIE, SPP, FS, SUM, MXR]);
const READABLE_S_MODE: Field = Field::combine(&[WRITEABLE_S_MODE, UXL]);
const WRITEABLE_M_MODE_KEEP_MPP: Field =
    Field::combine(&[WRITEABLE_S_MODE, MIE, MPIE, MPRV, TVM, TW, TSR]);
const WRITEABLE_M_MODE: Field = Field::combine(&[WRITEABLE_M_MODE_KEEP_MPP, MPP]);
const READABLE_M_MODE: Field = Field::combine(&[WRITEABLE_M_MODE, SXL, UXL]);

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
    pub fn set_mstatus(&mut self, val: u64) {
        let field = if MPP.check(val, MPP_ILLEGAL) {
            WRITEABLE_M_MODE_KEEP_MPP
        } else {
            WRITEABLE_M_MODE
        };
        self.set_field(field, val);
    }

    pub fn get_mstatus(&self) -> u64 {
        let mut val = self.get_field(READABLE_M_MODE);
        if self.is_fp_dirty() {
            val = SD.set(val, 1);
        }
        val
    }

    pub fn set_sstatus(&mut self, val: u64) {
        self.set_field(WRITEABLE_S_MODE, val);
    }

    pub fn get_sstatus(&self) -> u64 {
        let mut val = self.get_field(READABLE_S_MODE);
        if self.is_fp_dirty() {
            val = SD.set(val, 1)
        }
        val
    }

    pub fn is_fp_dirty(&self) -> bool {
        self.check_field(FS, FS_DIRTY)
    }

    pub fn is_fp_enabled(&self) -> bool {
        !self.check_field(FS, FS_OFF)
    }

    pub fn set_fp_dirty(&mut self) {
        self.set_field(FS, FS_DIRTY);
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

    pub fn get_mxr(&self) -> bool {
        self.get_field(MXR) != 0
    }

    pub fn get_sum(&self) -> bool {
        self.get_field(SUM) != 0
    }

    pub fn get_tsr(&self) -> u64 {
        self.get_field(TSR)
    }

    pub fn get_tvm(&self) -> u64 {
        self.get_field(TVM)
    }

    pub fn is_mie_enabled(&self) -> bool {
        self.get_field(MIE) != 0
    }

    pub fn is_sie_enabled(&self) -> bool {
        self.get_field(SIE) != 0
    }
}
