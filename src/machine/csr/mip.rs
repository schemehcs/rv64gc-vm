use crate::machine::csr::flag::{Field, Flag};

const MEIP: Field = Field::new(1, 11);
const SEIP: Field = Field::new(1, 9);
const MTIP: Field = Field::new(1, 7);
const STIP: Field = Field::new(1, 5);
const MSIP: Field = Field::new(1, 3);
const SSIP: Field = Field::new(1, 1);
const WRITEABLE_S_MODE: Field = SSIP;
const READABLE_S_MODE: Field = Field::combine(&[SEIP, STIP, WRITEABLE_S_MODE]);
const WRITEABLE_M_MODE: Field = READABLE_S_MODE;
const READABLE_M_MODE: Field = Field::combine(&[MEIP, MTIP, MSIP, WRITEABLE_M_MODE]);

#[derive(Default)]
pub struct Mip(u64);

impl Flag for Mip {
    fn get(&self) -> u64 {
        self.0
    }

    fn set(&mut self, val: u64) {
        self.0 = val;
    }
}

impl Mip {
    pub fn get_mip(&self) -> u64 {
        self.get_field(READABLE_M_MODE)
    }

    pub fn set_mip(&mut self, val: u64) {
        self.set_field(WRITEABLE_M_MODE, val);
    }

    pub fn set_clint_pending(&mut self, msip: bool, mtip: bool) {
        self.set_field(MSIP, u64::from(msip));
        self.set_field(MTIP, u64::from(mtip));
    }

    pub fn get_sip(&self) -> u64 {
        self.get_field(READABLE_S_MODE)
    }

    pub fn set_sip(&mut self, val: u64) {
        self.set_field(WRITEABLE_S_MODE, val);
    }
}
