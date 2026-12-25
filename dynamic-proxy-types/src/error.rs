use std::fmt::{Display, Formatter};

#[derive(Debug, PartialEq, Eq)]
pub enum InvocationError {
    ArgumentIndexOutOfBounds {
        index: usize,
        len: usize,
    },
    ArgumentNameNotFound {
        name: String,
    },
    ArgumentTypeMismatch {
        index: usize,
        expected: &'static str,
    },
    ReturnValueMissing {
        func_name: String,
        expected: &'static str,
    },
    ReturnTypeMismatch {
        func_name: String,
        expected: &'static str,
    },
}

impl Display for InvocationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            InvocationError::ArgumentIndexOutOfBounds { index, len } => {
                write!(
                    f,
                    "dynamic_proxy: argument index {index} is out of bounds for {len} arguments"
                )
            }
            InvocationError::ArgumentNameNotFound { name } => {
                write!(f, "dynamic_proxy: argument `{name}` was not found")
            }
            InvocationError::ArgumentTypeMismatch { index, expected } => {
                write!(
                    f,
                    "dynamic_proxy: argument at index {index} is not of expected type `{expected}`"
                )
            }
            InvocationError::ReturnValueMissing {
                func_name,
                expected,
            } => {
                write!(
                    f,
                    "dynamic_proxy: `{func_name}` did not set a return value of type `{expected}`"
                )
            }
            InvocationError::ReturnTypeMismatch {
                func_name,
                expected,
            } => {
                write!(
                    f,
                    "dynamic_proxy: `{func_name}` returned a value with the wrong type; expected `{expected}`"
                )
            }
        }
    }
}

impl std::error::Error for InvocationError {}
