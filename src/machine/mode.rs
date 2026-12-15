use std::fmt::Display;

use thiserror::Error;

#[derive(Debug, Error)]
#[error("mode error")]
pub struct ModeError;

#[derive(PartialOrd, Ord, PartialEq, Eq, Copy, Clone, Default)]
#[repr(u8)]
pub enum Mode {
    User = 0,
    Supervisor = 1,
    #[default]
    Machine = 3,
}

impl From<u8> for Mode {
    fn from(value: u8) -> Mode {
        match value {
            0 => Mode::User,
            1 => Mode::Supervisor,
            3 => Mode::Machine,
            _ => panic!("invalid privilege mode {}", value),
        }
    }
}

impl Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Mode::User => write!(f, "UserMode"),
            Mode::Supervisor => write!(f, "SupervisorMode"),
            Mode::Machine => write!(f, "MachineMode"),
        }
    }
}
