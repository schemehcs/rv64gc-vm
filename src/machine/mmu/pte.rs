use crate::machine::flag::Field;

const VALID: Field = Field::new(1, 0);
const READ: Field = Field::new(1, 1);
const WRITE: Field = Field::new(1, 2);
const EXECUTE: Field = Field::new(1, 3);
const USER: Field = Field::new(1, 4);
const GLOBAL: Field = Field::new(1, 5);
const ACCESSED: Field = Field::new(1, 6);
const DIRTY: Field = Field::new(1, 7);
const PPN: Field = Field::end_start(53, 10);
const PPN0: Field = Field::end_start(18, 10);
const PPN1: Field = Field::end_start(27, 19);
const PPN2: Field = Field::end_start(53, 28);

pub struct Pte {
    pub valid: bool,
    pub read: bool,
    pub write: bool,
    pub execute: bool,
    pub user: bool,
    pub _global: bool,
    pub accessed: bool,
    pub dirty: bool,
    pub ppns: [u16; 3],
    pub ppn: u64,
}

impl From<u64> for Pte {
    fn from(val: u64) -> Self {
        let valid = VALID.get_bool(val);
        let read = READ.get_bool(val);
        let write = WRITE.get_bool(val);
        let execute = EXECUTE.get_bool(val);
        let user = USER.get_bool(val);
        let _global = GLOBAL.get_bool(val);
        let accessed = ACCESSED.get_bool(val);
        let dirty = DIRTY.get_bool(val);
        let ppn2 = PPN2.get_pure(val) as u16;
        let ppn1 = PPN1.get_pure(val) as u16;
        let ppn0 = PPN0.get_pure(val) as u16;
        let ppns = [ppn0, ppn1, ppn2];
        let ppn = PPN.get_pure(val);
        Pte {
            valid,
            read,
            write,
            execute,
            user,
            _global,
            accessed,
            dirty,
            ppns,
            ppn,
        }
    }
}
