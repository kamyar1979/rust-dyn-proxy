use std::any::{Any, TypeId};
use std::ops::Deref;

use crate::InvocationError;

/// Contains invocation arguments, including function signature and arguments
pub struct InvocationInfo<'a> {
    /// Gets the name of the invoked function
    pub func_name: &'a str,
    /// Array containig the name of input arguments
    pub arg_names: &'a [&'a str],
    /// Array containing the values of the arguments as boxed dynamic value.
    pub arg_values: &'a [Box<dyn Any + Send + Sync>],
    /// Type id of the function result
    pub return_type: TypeId,
    /// The interceptor must set this value if the function has result
    pub return_value: Option<Box<dyn Any + Send + Sync>>,
}

impl<'a> InvocationInfo<'a> {
    pub fn set_return_value<T: 'static + Send + Sync>(&mut self, val: T) {
        let result: Box<dyn Any + Send + Sync> = Box::new(val);
        self.return_value = Some(result);
    }

    pub fn try_get_arg_value<T: 'static>(&self, index: usize) -> Result<&T, InvocationError> {
        self.arg_values
            .get(index)
            .ok_or(InvocationError::ArgumentIndexOutOfBounds {
                index,
                len: self.arg_values.len(),
            })?
            .downcast_ref::<T>()
            .ok_or(InvocationError::ArgumentTypeMismatch {
                index,
                expected: std::any::type_name::<T>(),
            })
    }

    pub fn get_arg_value<T: 'static>(&self, index: usize) -> &T {
        self.try_get_arg_value(index)
            .unwrap_or_else(|err| panic!("{err}"))
    }

    pub fn try_get_arg_value_by_name<T: 'static>(
        &self,
        name: &str,
    ) -> Result<&T, InvocationError> {
        let index = self
            .arg_names
            .iter()
            .position(|arg_name| *arg_name == name)
            .ok_or_else(|| InvocationError::ArgumentNameNotFound {
                name: name.to_string(),
            })?;
        self.try_get_arg_value(index)
    }

    pub fn get_arg_value_by_name<T: 'static>(&self, name: &str) -> &T {
        self.try_get_arg_value_by_name(name)
            .unwrap_or_else(|err| panic!("{err}"))
    }

    pub fn try_get_arg_type(&self, index: usize) -> Result<TypeId, InvocationError> {
        self.arg_values
            .get(index)
            .map(|value| value.deref().type_id())
            .ok_or(InvocationError::ArgumentIndexOutOfBounds {
                index,
                len: self.arg_values.len(),
            })
    }

    pub fn get_arg_type(&self, index: usize) -> TypeId {
        self.try_get_arg_type(index)
            .unwrap_or_else(|err| panic!("{err}"))
    }

    pub fn try_take_return_value<T: 'static>(&mut self) -> Result<T, InvocationError> {
        let value = self
            .return_value
            .take()
            .ok_or_else(|| InvocationError::ReturnValueMissing {
                func_name: self.func_name.to_string(),
                expected: std::any::type_name::<T>(),
            })?;

        match value.downcast::<T>() {
            Ok(value) => Ok(*value),
            Err(value) => {
                self.return_value = Some(value);
                Err(InvocationError::ReturnTypeMismatch {
                    func_name: self.func_name.to_string(),
                    expected: std::any::type_name::<T>(),
                })
            }
        }
    }
}
